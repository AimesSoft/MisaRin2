//! Offscreen CPU brush stroke and tip preview renderer using `misa_rin_engine::cpu_brush`.
//!
//! Produces transparent-background RGBA8 previews for:
//! - Brush preset lists & pickers (`240×48`)
//! - Brush Studio editor live stage (`520×160`)
//! - Brush tip shape thumbnails (`64×64`)

use std::f32::consts::PI;

use misa_rin_engine::cpu_brush::{
    cpu_brush_draw_krita_dabs_buildup, cpu_brush_draw_krita_dabs_wash, cpu_brush_draw_points,
    cpu_brush_sample_segment_points_with_residual, FlatKritaWashStore, KritaDab, StampPoint,
};
use misa_rin_engine::krita_brush::{KritaPaintInfo, KritaPaintMode};
use misa_rin_formats::brush_library::{BrushPreset, BrushShape, BrushShapeLibrary};

#[inline]
fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(PRIME);
    }
}

#[inline]
fn fnv1a_f64(hash: &mut u64, v: f64) {
    let norm = if v == 0.0 { 0.0 } else { v };
    fnv1a_update(hash, &norm.to_bits().to_le_bytes());
}

/// Compute a deterministic 64-bit fingerprint over all visual preset parameters, target size, and color.
pub fn brush_preview_hash(
    preset: &BrushPreset,
    width: u32,
    height: u32,
    stroke_color_argb: u32,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    fnv1a_update(&mut h, &width.to_le_bytes());
    fnv1a_update(&mut h, &height.to_le_bytes());
    fnv1a_update(&mut h, &stroke_color_argb.to_le_bytes());
    fnv1a_update(&mut h, &[preset.shape as u8]);
    let sid = preset.resolved_shape_id();
    fnv1a_update(&mut h, sid.as_bytes());
    fnv1a_update(&mut h, &[0xff]);
    fnv1a_f64(&mut h, preset.spacing);
    fnv1a_f64(&mut h, preset.hardness);
    fnv1a_f64(&mut h, preset.flow);
    fnv1a_f64(&mut h, preset.scatter);
    fnv1a_update(&mut h, &[u8::from(preset.random_rotation)]);
    fnv1a_update(&mut h, &[u8::from(preset.smooth_rotation)]);
    fnv1a_f64(&mut h, preset.rotation_jitter);
    fnv1a_update(&mut h, &preset.antialias_level.to_le_bytes());
    fnv1a_update(&mut h, &[u8::from(preset.hollow_enabled)]);
    fnv1a_f64(&mut h, preset.hollow_ratio);
    fnv1a_update(&mut h, &[u8::from(preset.hollow_erase_occluded_parts)]);
    fnv1a_update(&mut h, &[u8::from(preset.auto_sharp_taper)]);
    fnv1a_update(&mut h, &[u8::from(preset.snap_to_pixel)]);
    fnv1a_update(&mut h, &[u8::from(preset.screentone_enabled)]);
    fnv1a_f64(&mut h, preset.screentone_spacing);
    fnv1a_f64(&mut h, preset.screentone_dot_size);
    fnv1a_f64(&mut h, preset.screentone_rotation);
    fnv1a_f64(&mut h, preset.screentone_softness);
    fnv1a_update(&mut h, &[preset.screentone_shape as u8]);
    // Krita Pixel Brush 1:1 fields
    fnv1a_f64(&mut h, preset.ratio);
    fnv1a_f64(&mut h, preset.hfade);
    fnv1a_f64(&mut h, preset.vfade);
    fnv1a_update(&mut h, &preset.spikes.to_le_bytes());
    fnv1a_f64(&mut h, preset.density);
    fnv1a_f64(&mut h, preset.randomness);
    fnv1a_update(&mut h, &[u8::from(preset.use_auto_spacing)]);
    fnv1a_f64(&mut h, preset.auto_spacing_coeff);
    fnv1a_update(&mut h, &[u8::from(preset.isotropic_spacing)]);
    fnv1a_update(&mut h, &preset.paint_mode.to_le_bytes());
    fnv1a_update(&mut h, &[u8::from(preset.creamy_alpha_darken)]);
    fnv1a_f64(&mut h, preset.opacity);
    for (enabled, curve, sensor) in [
        (preset.size_dynamics_enabled, &preset.size_curve, &preset.size_sensor),
        (preset.opacity_dynamics_enabled, &preset.opacity_curve, &preset.opacity_sensor),
        (preset.flow_dynamics_enabled, &preset.flow_curve, &preset.flow_sensor),
        (preset.softness_dynamics_enabled, &preset.softness_curve, &preset.softness_sensor),
        (preset.rotation_dynamics_enabled, &preset.rotation_curve, &preset.rotation_sensor),
        (preset.ratio_dynamics_enabled, &preset.ratio_curve, &preset.ratio_sensor),
    ] {
        fnv1a_update(&mut h, &[u8::from(enabled)]);
        fnv1a_update(&mut h, curve.as_bytes());
        fnv1a_update(&mut h, &[0xfe]);
        fnv1a_update(&mut h, sensor.as_bytes());
        fnv1a_update(&mut h, &[0xff]);
    }
    fnv1a_update(&mut h, &preset.curve_combine_mode.to_le_bytes());
    h
}

#[inline]
fn cubic_bezier(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let uuu = uu * u;
    let ttt = tt * t;
    let x = uuu * p0.0 + 3.0 * uu * t * p1.0 + 3.0 * u * tt * p2.0 + ttt * p3.0;
    let y = uuu * p0.1 + 3.0 * uu * t * p1.1 + 3.0 * u * tt * p2.1 + ttt * p3.1;
    (x, y)
}

#[inline]
fn argb_vec_to_rgba_bytes(pixels: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for &px in pixels {
        let a = ((px >> 24) & 0xff) as u8;
        let r = ((px >> 16) & 0xff) as u8;
        let g = ((px >> 8) & 0xff) as u8;
        let b = (px & 0xff) as u8;
        out.extend_from_slice(&[r, g, b, a]);
    }
    out
}

/// Render an S-curve stroke preview for `preset` onto a transparent `width × height` RGBA8 buffer.
pub fn render_brush_stroke_preview_rgba(
    preset: &BrushPreset,
    shape_library: &mut BrushShapeLibrary,
    width: u32,
    height: u32,
    stroke_color_argb: u32,
) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let sanitized = preset.sanitized();
    let w = width as f32;
    let h = height as f32;
    let scale = (h / 24.0).clamp(1.0, 3.0);
    let pad_x = (6.0 * scale).min(w * 0.12);
    let pad_y = (4.0 * scale).min(h * 0.22);
    let iw = (w - pad_x * 2.0).max(4.0);
    let ih = (h - pad_y * 2.0).max(4.0);

    let radius_ratio = if height >= 120 { 0.16 } else { 0.20 };
    let base_radius = ((2.2 * scale).max(ih * radius_ratio)).clamp(1.5, ih * 0.34);

    let p0 = (pad_x, pad_y + ih * 0.65);
    let p1 = (pad_x + iw * 0.30, pad_y + ih * 0.10);
    let p2 = (pad_x + iw * 0.65, pad_y + ih * 0.90);
    let p3 = (pad_x + iw, pad_y + ih * 0.35);

    let custom_mask: Option<(u32, u32, Vec<u8>)> = {
        let sid = sanitized.resolved_shape_id();
        if matches!(sid.as_str(), "circle" | "triangle" | "square" | "star") {
            None
        } else {
            shape_library
                .load_raster(&sid, Some(128))
                .ok()
                .map(|r| (r.width, r.height, r.packed_mask()))
        }
    };
    let cm_dims = custom_mask.as_ref().map(|(cw, ch, _)| (*cw, *ch));

    const SEGMENTS: usize = 36;
    let mut curve_pts: Vec<(f32, f32, f32)> = Vec::with_capacity(SEGMENTS + 1);
    for i in 0..=SEGMENTS {
        let t = (i as f32) / (SEGMENTS as f32);
        let (x, y) = cubic_bezier(p0, p1, p2, p3, t);
        let r = if sanitized.auto_sharp_taper {
            (base_radius * (0.16 + 0.84 * (PI * t).sin())).max(0.6)
        } else {
            base_radius
        };
        curve_pts.push((x, y, r));
    }

    let mut stamps: Vec<StampPoint> = Vec::with_capacity(256);
    let mut residual = 0.0f32;
    let spacing = sanitized.spacing.clamp(0.02, 2.5) as f32;
    let scatter = sanitized.scatter.clamp(0.0, 1.0) as f32;
    let rot_jitter = sanitized.rotation_jitter.clamp(0.0, 1.0) as f32;
    let brush_shape = sanitized.shape as u32;

    for (idx, win) in curve_pts.windows(2).enumerate() {
        let (x0, y0, r0) = win[0];
        let (x1, y1, r1) = win[1];
        cpu_brush_sample_segment_points_with_residual(
            &mut stamps,
            x0,
            y0,
            x1,
            y1,
            r0,
            r1,
            brush_shape,
            idx == 0,
            sanitized.random_rotation,
            sanitized.smooth_rotation,
            0x5A17_9B3Du32.wrapping_add(idx as u32),
            rot_jitter,
            spacing,
            scatter,
            sanitized.snap_to_pixel,
            cm_dims,
            &mut residual,
        );
    }
    if stamps.is_empty() {
        stamps.push(StampPoint {
            x: w * 0.5,
            y: h * 0.5,
            radius: base_radius,
            alpha: 1.0,
            rot_sin: 0.0,
            rot_cos: 1.0,
        });
    }

    let flow_alpha = (((stroke_color_argb >> 24) & 0xff) as f64 * sanitized.flow.clamp(0.01, 1.0))
        .round()
        .clamp(1.0, 255.0) as u32;
    let effective_color = (flow_alpha << 24) | (stroke_color_argb & 0x00FF_FFFF);
    let aa = if sanitized.snap_to_pixel {
        0
    } else {
        sanitized.antialias_level.clamp(0, 9) as u32
    };
    let softness = (1.0 - sanitized.hardness).clamp(0.0, 1.0) as f32;
    let cm_ref = custom_mask
        .as_ref()
        .map(|(cw, ch, buf)| (*cw, *ch, buf.as_slice()));

    let mut pixels = vec![0u32; (width as usize).saturating_mul(height as usize)];
    if !sanitized.snap_to_pixel && !(sanitized.hollow_enabled && sanitized.hollow_ratio > 0.0001) {
        let dyn_k = sanitized.build_krita_dynamics();
        let dabs: Vec<KritaDab> = stamps
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let p = if base_radius > 1e-4 {
                    ((s.radius / base_radius) as f64).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let info = KritaPaintInfo {
                    pressure: p,
                    dab_index: idx as u32,
                    ..KritaPaintInfo::default()
                };
                let size_mult = if dyn_k.size.enabled {
                    dyn_k.eval_size(&info)
                } else {
                    p
                };
                KritaDab {
                    x: s.x,
                    y: s.y,
                    diameter: ((base_radius as f64 * size_mult).max(0.25) * 2.0) as f32,
                    ratio: dyn_k.eval_ratio(&info, sanitized.ratio) as f32,
                    hfade: sanitized.hfade as f32,
                    vfade: sanitized.vfade as f32,
                    softness: dyn_k.eval_softness(&info) as f32,
                    spikes: sanitized.spikes,
                    opacity: dyn_k.eval_opacity(&info, 1.0) as f32,
                    flow: dyn_k.eval_flow(&info, sanitized.flow) as f32,
                    rot_sin: s.rot_sin,
                    rot_cos: s.rot_cos,
                    density: sanitized.density as f32,
                    randomness: sanitized.randomness as f32,
                    seed: idx as u32,
                }
            })
            .collect();
        if KritaPaintMode::from_u32(sanitized.paint_mode) == KritaPaintMode::Wash {
            let mut flat = FlatKritaWashStore::from_pixels(&pixels, width, height);
            cpu_brush_draw_krita_dabs_wash(
                &mut pixels,
                width,
                height,
                &dabs,
                stroke_color_argb,
                sanitized.opacity as f32,
                brush_shape,
                aa,
                false,
                sanitized.creamy_alpha_darken,
                cm_ref,
                None,
                sanitized.screentone_enabled,
                sanitized.screentone_spacing as f32,
                sanitized.screentone_dot_size as f32,
                sanitized.screentone_rotation as f32,
                sanitized.screentone_softness as f32,
                sanitized.screentone_shape as u32,
                &mut flat,
            );
        } else {
            cpu_brush_draw_krita_dabs_buildup(
                &mut pixels,
                width,
                height,
                &dabs,
                stroke_color_argb,
                sanitized.opacity as f32,
                brush_shape,
                aa,
                false,
                cm_ref,
                None,
                sanitized.screentone_enabled,
                sanitized.screentone_spacing as f32,
                sanitized.screentone_dot_size as f32,
                sanitized.screentone_rotation as f32,
                sanitized.screentone_softness as f32,
                sanitized.screentone_shape as u32,
            );
        }
    } else {
        let use_wash = !sanitized.snap_to_pixel && sanitized.flow >= 0.99 && aa > 0;
        cpu_brush_draw_points(
            &mut pixels,
            width,
            height,
            &stamps,
            effective_color,
            brush_shape,
            aa,
            softness,
            false,
            !use_wash,
            cm_ref,
            None,
            sanitized.screentone_enabled,
            sanitized.screentone_spacing as f32,
            sanitized.screentone_dot_size as f32,
            sanitized.screentone_rotation as f32,
            sanitized.screentone_softness as f32,
            sanitized.screentone_shape as u32,
        );
    }

    if sanitized.hollow_enabled && sanitized.hollow_ratio > 0.0001 {
        let ratio = sanitized.hollow_ratio.clamp(0.0, 0.98) as f32;
        let inner_stamps: Vec<StampPoint> = stamps
            .iter()
            .map(|s| StampPoint {
                radius: (s.radius * ratio).max(0.35),
                ..*s
            })
            .collect();
        cpu_brush_draw_points(
            &mut pixels,
            width,
            height,
            &inner_stamps,
            0xFFFF_FFFF,
            brush_shape,
            aa,
            softness,
            true,
            true,
            cm_ref,
            None,
            false,
            10.0,
            0.6,
            45.0,
            0.0,
            0,
        );
    }

    argb_vec_to_rgba_bytes(&pixels)
}

/// Render a centered single-stamp thumbnail of a brush tip shape (`size × size` RGBA8).
pub fn render_brush_tip_preview_rgba(
    shape_library: &mut BrushShapeLibrary,
    shape_id: &str,
    size: u32,
    color_argb: u32,
) -> Vec<u8> {
    if size == 0 {
        return Vec::new();
    }
    let builtin_shape = BrushShape::from_id(shape_id);
    let custom_mask: Option<(u32, u32, Vec<u8>)> = if builtin_shape.is_some() {
        None
    } else {
        shape_library
            .load_raster(shape_id, Some(128))
            .ok()
            .map(|r| (r.width, r.height, r.packed_mask()))
    };
    let cm_ref = custom_mask
        .as_ref()
        .map(|(cw, ch, buf)| (*cw, *ch, buf.as_slice()));
    let shape_idx = builtin_shape.unwrap_or(BrushShape::Circle) as u32;
    let center = (size as f32) * 0.5;
    let radius = ((size as f32) * 0.36).max(2.0);
    let pt = StampPoint {
        x: center,
        y: center,
        radius,
        alpha: 1.0,
        rot_sin: 0.0,
        rot_cos: 1.0,
    };
    let mut pixels = vec![0u32; (size as usize).saturating_mul(size as usize)];
    cpu_brush_draw_points(
        &mut pixels,
        size,
        size,
        &[pt],
        color_argb,
        shape_idx,
        2,
        0.02,
        false,
        true,
        cm_ref,
        None,
        false,
        10.0,
        0.6,
        45.0,
        0.0,
        0,
    );
    argb_vec_to_rgba_bytes(&pixels)
}
