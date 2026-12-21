//! Offscreen CPU brush stroke and tip preview renderer using `misa_rin_engine::cpu_brush`.
//!
//! Produces transparent-background RGBA8 previews for:
//! - Brush preset lists & pickers (`240×48`)
//! - Brush Studio editor live stage (`520×160`)
//! - Brush tip shape thumbnails (`64×64`)

use misa_rin_engine::brush_math::{StrokePaintMode, StrokeSampleInfo, apply_hsv_jitter};
use misa_rin_engine::cpu_brush::{
    BrushDab, BrushRenderExtras, FlatBrushWashStore, MaskedBrushTip, PatternTexture,
    SmudgeBrushParams, SmudgeStrokeState, StampPoint, cpu_brush_draw_dabs_buildup_ex,
    cpu_brush_draw_dabs_wash_ex, cpu_brush_draw_points, cpu_brush_draw_points_ex,
    cpu_brush_draw_smudge, cpu_brush_sample_segment_points_with_residual,
};
use misa_rin_formats::brush_library::{BrushPreset, BrushShape, BrushShapeLibrary, BrushTipAsset};
use misa_rin_formats::pattern_library::{BrushPatternAsset, BrushPatternLibrary};
use std::sync::Arc;

fn pack_alpha_soft_pair(alpha: &[u8], soft: &[u8]) -> Vec<u8> {
    let n = alpha.len().min(soft.len());
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        out.push(alpha[i]);
        out.push(soft[i]);
    }
    out
}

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
    fnv1a_update(&mut h, &[u8::from(preset.snap_to_pixel)]);
    fnv1a_update(&mut h, &[u8::from(preset.screentone_enabled)]);
    fnv1a_f64(&mut h, preset.screentone_spacing);
    fnv1a_f64(&mut h, preset.screentone_dot_size);
    fnv1a_f64(&mut h, preset.screentone_rotation);
    fnv1a_f64(&mut h, preset.screentone_softness);
    fnv1a_update(&mut h, &[preset.screentone_shape as u8]);
    // Pixel Brush tip optics & dynamics fields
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
        (
            preset.size_dynamics_enabled,
            &preset.size_curve,
            &preset.size_sensor,
        ),
        (
            preset.opacity_dynamics_enabled,
            &preset.opacity_curve,
            &preset.opacity_sensor,
        ),
        (
            preset.flow_dynamics_enabled,
            &preset.flow_curve,
            &preset.flow_sensor,
        ),
        (
            preset.softness_dynamics_enabled,
            &preset.softness_curve,
            &preset.softness_sensor,
        ),
        (
            preset.rotation_dynamics_enabled,
            &preset.rotation_curve,
            &preset.rotation_sensor,
        ),
        (
            preset.ratio_dynamics_enabled,
            &preset.ratio_curve,
            &preset.ratio_sensor,
        ),
        (
            preset.spacing_dynamics_enabled,
            &preset.spacing_curve,
            &preset.spacing_sensor,
        ),
        (
            preset.scatter_dynamics_enabled,
            &preset.scatter_curve,
            &preset.scatter_sensor,
        ),
        (
            preset.hue_dynamics_enabled,
            &preset.hue_curve,
            &preset.hue_sensor,
        ),
        (
            preset.saturation_dynamics_enabled,
            &preset.saturation_curve,
            &preset.saturation_sensor,
        ),
        (
            preset.value_dynamics_enabled,
            &preset.value_curve,
            &preset.value_sensor,
        ),
    ] {
        fnv1a_update(&mut h, &[u8::from(enabled)]);
        fnv1a_update(&mut h, curve.as_bytes());
        fnv1a_update(&mut h, &[0xfe]);
        fnv1a_update(&mut h, sensor.as_bytes());
        fnv1a_update(&mut h, &[0xff]);
    }
    fnv1a_update(&mut h, &preset.curve_combine_mode.to_le_bytes());
    // Blend mode, Masked Brush, Pattern texture, HSV Color Jitter
    fnv1a_update(&mut h, &[preset.blend_mode as u8]);
    fnv1a_update(&mut h, &[u8::from(preset.masked_brush_enabled)]);
    fnv1a_update(&mut h, &[preset.masked_brush_shape as u8]);
    if let Some(ref msid) = preset.masked_brush_shape_id {
        fnv1a_update(&mut h, msid.as_bytes());
    }
    fnv1a_update(&mut h, &[0xfd]);
    fnv1a_f64(&mut h, preset.masked_brush_size_scale);
    fnv1a_f64(&mut h, preset.masked_brush_hardness);
    fnv1a_f64(&mut h, preset.masked_brush_ratio);
    fnv1a_f64(&mut h, preset.masked_brush_rotation);
    fnv1a_f64(&mut h, preset.masked_brush_rotation_jitter);
    fnv1a_f64(&mut h, preset.masked_brush_scatter);
    fnv1a_update(&mut h, &preset.masked_brush_blend_mode.to_le_bytes());
    fnv1a_f64(&mut h, preset.masked_brush_opacity);
    fnv1a_update(&mut h, &[u8::from(preset.pattern_enabled)]);
    if let Some(ref pid) = preset.pattern_id {
        fnv1a_update(&mut h, pid.as_bytes());
    }
    fnv1a_update(&mut h, &[0xfc]);
    fnv1a_f64(&mut h, preset.pattern_scale);
    fnv1a_f64(&mut h, preset.pattern_strength);
    fnv1a_update(&mut h, &preset.pattern_mode.to_le_bytes());
    fnv1a_update(&mut h, &[u8::from(preset.pattern_invert)]);
    fnv1a_update(&mut h, &[u8::from(preset.color_dynamics_enabled)]);
    fnv1a_f64(&mut h, preset.hue_jitter);
    fnv1a_f64(&mut h, preset.saturation_jitter);
    fnv1a_f64(&mut h, preset.value_jitter);
    fnv1a_update(&mut h, &[u8::from(preset.is_eraser)]);
    fnv1a_update(&mut h, &[u8::from(preset.smudge_enabled)]);
    fnv1a_f64(&mut h, preset.smudge_rate);
    fnv1a_f64(&mut h, preset.color_rate);
    fnv1a_update(&mut h, &[u8::from(preset.smudge_dulling)]);
    fnv1a_update(&mut h, &[u8::from(preset.smudge_overlay)]);
    if let Some(ref eng) = preset.source_engine {
        fnv1a_update(&mut h, eng.as_bytes());
    }
    h
}

#[inline]
fn preview_rand01(index: u32, salt: u32) -> f64 {
    let mut x = index.wrapping_mul(0x9E37_79B9) ^ salt;
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x as f64) / (u32::MAX as f64)
}

#[inline]
fn cubic_bezier(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> (f32, f32) {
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
    pattern_library: &BrushPatternLibrary,
    width: u32,
    height: u32,
    stroke_color_argb: u32,
) -> Vec<u8> {
    let stroke = prepare_stroke(preset, shape_library, pattern_library);
    render_stroke(&stroke, width, height, stroke_color_argb)
}

/// Own just the selected resources. The media worker never needs the active core,
/// even if the user edits or deletes the brush while its preview is rendering.
pub(crate) struct StrokePreview {
    preset: BrushPreset,
    tip: Option<Arc<BrushTipAsset>>,
    masked_tip: Option<Arc<BrushTipAsset>>,
    pattern: Option<BrushPatternAsset>,
    paper: Option<BrushPatternAsset>,
}

pub(crate) fn prepare_stroke(
    preset: &BrushPreset,
    shapes: &mut BrushShapeLibrary,
    patterns: &BrushPatternLibrary,
) -> StrokePreview {
    let preset = preset.sanitized();
    let mut tip = |id: &str| match id {
        "" | "circle" | "triangle" | "square" | "star" => None,
        _ => shapes.tip_asset(id, Some(128)).ok().cloned(),
    };
    StrokePreview {
        tip: tip(&preset.resolved_shape_id()),
        masked_tip: preset
            .masked_brush_shape_id
            .as_deref()
            .filter(|_| preset.masked_brush_enabled)
            .and_then(tip),
        pattern: preset
            .pattern_id
            .as_deref()
            .filter(|_| preset.pattern_enabled)
            .and_then(|id| patterns.asset(id)),
        paper: if preset.pattern_enabled {
            patterns.asset("paper_fine")
        } else {
            None
        },
        preset,
    }
}

pub(crate) fn render_stroke(
    stroke: &StrokePreview,
    width: u32,
    height: u32,
    stroke_color_argb: u32,
) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let sanitized = &stroke.preset;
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

    let mut custom_mask: Option<(u32, u32, Vec<u8>)> = None;
    let mut custom_rgba_tip: Option<(u32, u32, Vec<u32>)> = None;
    let mut custom_extra_masks: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    let mut frame_selection_mode: u32 = 0;
    if let Some(r) = stroke.tip.as_ref().and_then(|asset| asset.raster().ok()) {
        let packed0 = r.packed_mask();
        if !r.extra_frames.is_empty() {
            custom_extra_masks.push((r.width, r.height, packed0.clone()));
            for (fw, fh, fa, fs) in &r.extra_frames {
                custom_extra_masks.push((*fw, *fh, pack_alpha_soft_pair(fa, fs)));
            }
            frame_selection_mode = r.frame_selection_mode;
        }
        if !sanitized.is_eraser {
            if let Some(ref rgba) = r.rgba {
                custom_rgba_tip = Some((r.width, r.height, rgba.clone()));
            }
        }
        custom_mask = Some((r.width, r.height, packed0));
    }
    let masked_custom_mask = stroke
        .masked_tip
        .as_ref()
        .and_then(|asset| asset.raster().ok())
        .map(|r| (r.width, r.height, r.packed_mask()));
    let cm_dims = custom_mask.as_ref().map(|(cw, ch, _)| (*cw, *ch));

    const SEGMENTS: usize = 36;
    let mut curve_pts: Vec<(f32, f32, f32)> = Vec::with_capacity(SEGMENTS + 1);
    for i in 0..=SEGMENTS {
        let t = (i as f32) / (SEGMENTS as f32);
        let (x, y) = cubic_bezier(p0, p1, p2, p3, t);
        curve_pts.push((x, y, base_radius));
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
    let extra_mask_slices: Vec<(u32, u32, &[u8])> = custom_extra_masks
        .iter()
        .map(|(fw, fh, data)| (*fw, *fh, data.as_slice()))
        .collect();
    let extras = BrushRenderExtras {
        // Preview strokes render onto a transparent card background; always use Normal
        // blending so additive/overlay/screen/eraser presets show clear stroke silhouettes.
        blend_mode: 0,
        alpha_lock: false,
        masked_brush: if sanitized.masked_brush_enabled {
            Some(MaskedBrushTip {
                shape: sanitized.masked_brush_shape as u32,
                custom_mask: masked_custom_mask
                    .as_ref()
                    .map(|(cw, ch, buf)| (*cw, *ch, buf.as_slice())),
                size_scale: sanitized.masked_brush_size_scale.clamp(0.05, 4.0) as f32,
                hardness: sanitized.masked_brush_hardness.clamp(0.0, 1.0) as f32,
                ratio: sanitized.masked_brush_ratio.clamp(0.01, 1.0) as f32,
                rotation_rad: sanitized
                    .masked_brush_rotation
                    .clamp(-180.0, 180.0)
                    .to_radians() as f32,
                rotation_jitter: sanitized.masked_brush_rotation_jitter.clamp(0.0, 1.0) as f32,
                scatter: sanitized.masked_brush_scatter.clamp(0.0, 2.0) as f32,
                blend_mode: sanitized.masked_brush_blend_mode.min(3),
                opacity: sanitized.masked_brush_opacity.clamp(0.0, 1.0) as f32,
            })
        } else {
            None
        },
        pattern: if sanitized.pattern_enabled {
            stroke
                .pattern
                .as_ref()
                .and_then(BrushPatternAsset::raster)
                .or_else(|| stroke.paper.as_ref().and_then(BrushPatternAsset::raster))
                .map(|r| PatternTexture {
                    width: r.width,
                    height: r.height,
                    gray: &r.gray,
                    scale: sanitized.pattern_scale.clamp(0.1, 10.0) as f32,
                    strength: sanitized.pattern_strength.clamp(0.0, 1.0) as f32,
                    mode: sanitized.pattern_mode.min(2),
                    invert: sanitized.pattern_invert,
                    offset_x: 0.0,
                    offset_y: 0.0,
                })
        } else {
            None
        },
        rgba_tip: if sanitized.is_eraser {
            None
        } else {
            custom_rgba_tip
                .as_ref()
                .map(|(rw, rh, data)| (*rw, *rh, data.as_slice()))
        },
        extra_masks: (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        frame_selection_mode,
    };

    let mut pixels = vec![0u32; (width as usize).saturating_mul(height as usize)];
    if !sanitized.snap_to_pixel && !(sanitized.hollow_enabled && sanitized.hollow_ratio > 0.0001) {
        let dyn_k = sanitized.build_dynamics();
        let color_jitter_active = sanitized.color_dynamics_enabled
            && (sanitized.hue_jitter > 1e-6
                || sanitized.saturation_jitter > 1e-6
                || sanitized.value_jitter > 1e-6
                || dyn_k.hue.enabled
                || dyn_k.saturation.enabled
                || dyn_k.value.enabled);
        let mut dab_colors: Option<Vec<u32>> = if color_jitter_active {
            Some(Vec::with_capacity(stamps.len()))
        } else {
            None
        };
        let total_stamps = stamps.len().max(1);
        let dabs: Vec<BrushDab> = stamps
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let frac = if total_stamps > 1 {
                    (idx as f64) / ((total_stamps - 1) as f64)
                } else {
                    0.5
                };
                // Smooth bell-shaped preview pressure (0.30 at ends -> 1.0 in mid-stroke) so
                // pressure-sensitive size/opacity curves (including Airbrush_eraser / Airbrush_linear)
                // showcase natural tapering while staying clearly visible across the card.
                let p = 0.30 + 0.70 * (std::f64::consts::PI * frac).sin();
                let info = StrokeSampleInfo {
                    pressure: p,
                    dab_index: idx as u32,
                    fuzzy_dab: preview_rand01(idx as u32, 0x9E37_79B1),
                    fuzzy_stroke: 0.5,
                    ..StrokeSampleInfo::default()
                };
                let size_mult = if dyn_k.size.enabled {
                    dyn_k.eval_size(&info).max(0.18)
                } else {
                    1.0
                };
                if let Some(ref mut colors) = dab_colors {
                    let h_amp = if sanitized.hue_jitter > 1e-6 {
                        sanitized.hue_jitter
                    } else if dyn_k.hue.enabled {
                        1.0
                    } else {
                        0.0
                    };
                    let s_amp = if sanitized.saturation_jitter > 1e-6 {
                        sanitized.saturation_jitter
                    } else if dyn_k.saturation.enabled {
                        1.0
                    } else {
                        0.0
                    };
                    let v_amp = if sanitized.value_jitter > 1e-6 {
                        sanitized.value_jitter
                    } else if dyn_k.value.enabled {
                        1.0
                    } else {
                        0.0
                    };
                    let info_h = StrokeSampleInfo {
                        fuzzy_dab: preview_rand01(idx as u32, 0x517C_C1B7),
                        ..info
                    };
                    let info_s = StrokeSampleInfo {
                        fuzzy_dab: preview_rand01(idx as u32, 0x6C62_272E),
                        ..info
                    };
                    let info_v = StrokeSampleInfo {
                        fuzzy_dab: preview_rand01(idx as u32, 0x94D0_49BB),
                        ..info
                    };
                    let dh = (dyn_k.eval_hue_delta(&info_h, h_amp) * 180.0) as f32;
                    let ds = dyn_k.eval_saturation_delta(&info_s, s_amp) as f32;
                    let dv = dyn_k.eval_value_delta(&info_v, v_amp) as f32;
                    colors.push(apply_hsv_jitter(stroke_color_argb, dh, ds, dv));
                }
                let raw_op = dyn_k.eval_opacity(&info, 1.0);
                let raw_fl = dyn_k.eval_flow(&info, sanitized.flow);
                BrushDab {
                    x: s.x,
                    y: s.y,
                    diameter: ((base_radius as f64 * size_mult).max(0.5) * 2.0) as f32,
                    ratio: dyn_k.eval_ratio(&info, sanitized.ratio) as f32,
                    hfade: sanitized.hfade as f32,
                    vfade: sanitized.vfade as f32,
                    softness: dyn_k.eval_softness(&info) as f32,
                    spikes: sanitized.spikes,
                    opacity: raw_op.max(0.18) as f32,
                    flow: raw_fl.max(0.12) as f32,
                    rot_sin: s.rot_sin,
                    rot_cos: s.rot_cos,
                    density: sanitized.density as f32,
                    randomness: sanitized.randomness as f32,
                    seed: idx as u32,
                }
            })
            .collect();
        let preview_stroke_opacity = sanitized.opacity.clamp(0.28, 1.0) as f32;
        if sanitized.smudge_enabled && !sanitized.is_eraser {
            // Seed soft pigment patches along the opening third of the preview curve so pure-smudge
            // presets (`color_rate == 0`) visibly smear pigment along the S-curve.
            let seed_r = (base_radius * 1.25).max(3.5);
            let mut seed_dabs = Vec::with_capacity(4);
            for (k, t_seed) in [0.0f32, 0.10, 0.22, 0.34].into_iter().enumerate() {
                let (sx, sy) = cubic_bezier(p0, p1, p2, p3, t_seed);
                seed_dabs.push(BrushDab {
                    x: sx,
                    y: sy,
                    diameter: seed_r * 2.0 * (1.0 - t_seed * 0.4),
                    ratio: 1.0,
                    hfade: 0.45,
                    vfade: 0.45,
                    softness: 0.5,
                    spikes: 2,
                    opacity: (0.95 - t_seed * 0.9).max(0.45),
                    flow: 1.0,
                    rot_sin: 0.0,
                    rot_cos: 1.0,
                    density: 1.0,
                    randomness: 0.0,
                    seed: (k as u32) + 1,
                });
            }
            let seed_extras = BrushRenderExtras::default();
            cpu_brush_draw_dabs_buildup_ex(
                &mut pixels,
                width,
                height,
                &seed_dabs,
                stroke_color_argb,
                0.95,
                0,
                aa,
                false,
                None,
                None,
                false,
                10.0,
                0.6,
                45.0,
                0.0,
                0,
                None,
                &seed_extras,
            );
            let mut smudge_rate = sanitized.smudge_rate.clamp(0.0, 1.0) as f32;
            let mut color_rate = sanitized.color_rate.clamp(0.0, 1.0) as f32;
            if smudge_rate < 0.05 && color_rate < 0.05 {
                smudge_rate = 0.65;
                color_rate = 0.25;
            }
            let smudge_params = SmudgeBrushParams {
                smudge_rate,
                color_rate,
                dulling: sanitized.smudge_dulling,
                overlay: false,
            };
            let mut smudge_state = SmudgeStrokeState::default();
            cpu_brush_draw_smudge(
                &mut pixels,
                width,
                height,
                &dabs,
                stroke_color_argb,
                preview_stroke_opacity,
                brush_shape,
                aa,
                cm_ref,
                None,
                &extras,
                smudge_params,
                None,
                &mut smudge_state,
            );
        } else if StrokePaintMode::from_u32(sanitized.paint_mode) == StrokePaintMode::Wash {
            let mut flat = FlatBrushWashStore::from_pixels(&pixels, width, height);
            cpu_brush_draw_dabs_wash_ex(
                &mut pixels,
                width,
                height,
                &dabs,
                stroke_color_argb,
                preview_stroke_opacity,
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
                dab_colors.as_deref(),
                &extras,
                &mut flat,
            );
        } else {
            cpu_brush_draw_dabs_buildup_ex(
                &mut pixels,
                width,
                height,
                &dabs,
                stroke_color_argb,
                preview_stroke_opacity,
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
                dab_colors.as_deref(),
                &extras,
            );
        }
    } else {
        let use_wash = !sanitized.snap_to_pixel && sanitized.flow >= 0.99 && aa > 0;
        cpu_brush_draw_points_ex(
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
            &extras,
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
    let asset = shape_library
        .tip_asset(shape_id, Some(128))
        .ok()
        .map(AsRef::as_ref);
    render_tip(asset, shape_id, size, color_argb)
}

pub(crate) fn render_tip(
    asset: Option<&BrushTipAsset>,
    shape_id: &str,
    size: u32,
    color_argb: u32,
) -> Vec<u8> {
    if size == 0 {
        return Vec::new();
    }
    let builtin_shape = BrushShape::from_id(shape_id);
    let mut custom_mask: Option<(u32, u32, Vec<u8>)> = None;
    let mut custom_rgba_tip: Option<(u32, u32, Vec<u32>)> = None;
    if builtin_shape.is_none() {
        if let Some(r) = asset.and_then(|asset| asset.raster().ok()) {
            custom_mask = Some((r.width, r.height, r.packed_mask()));
            if let Some(ref rgba) = r.rgba {
                custom_rgba_tip = Some((r.width, r.height, rgba.clone()));
            }
        }
    }
    let cm_ref = custom_mask
        .as_ref()
        .map(|(cw, ch, buf)| (*cw, *ch, buf.as_slice()));
    let tip_extras = BrushRenderExtras {
        rgba_tip: custom_rgba_tip
            .as_ref()
            .map(|(rw, rh, buf)| (*rw, *rh, buf.as_slice())),
        ..BrushRenderExtras::default()
    };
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
    cpu_brush_draw_points_ex(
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
        &tip_extras,
    );
    argb_vec_to_rgba_bytes(&pixels)
}
