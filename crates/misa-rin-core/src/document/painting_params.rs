//! Brush draw parameters, active stroke session state, and symmetry geometry helpers.

use super::*;

/// Lightweight `Copy` rasterization parameters extracted from `BrushPreset` so
/// high-frequency `POINTER_MOVE` paths never heap-clone preset strings.
#[derive(Clone, Copy, Debug)]
pub struct BrushDrawParams {
    pub shape: u32,
    pub spacing: f32,
    pub hardness: f32,
    pub flow: f64,
    pub scatter: f32,
    pub random_rotation: bool,
    pub smooth_rotation: bool,
    pub rotation_jitter: f32,
    pub antialias_level: u32,
    pub hollow_enabled: bool,
    pub hollow_ratio: f32,
    pub hollow_erase_occluded_parts: bool,
    pub snap_to_pixel: bool,
    pub screentone_enabled: bool,
    pub screentone_spacing: f32,
    pub screentone_dot_size: f32,
    pub screentone_rotation: f32,
    pub screentone_softness: f32,
    pub screentone_shape: u32,
    pub ratio: f32,
    pub hfade: f32,
    pub vfade: f32,
    pub spikes: u32,
    pub density: f32,
    pub randomness: f32,
    pub use_auto_spacing: bool,
    pub auto_spacing_coeff: f32,
    pub isotropic_spacing: bool,
    pub paint_mode: StrokePaintMode,
    pub creamy_alpha_darken: bool,
    pub opacity: f32,
    pub blend_mode: u8,
    pub masked_brush_enabled: bool,
    pub masked_brush_shape: u32,
    pub masked_brush_size_scale: f32,
    pub masked_brush_hardness: f32,
    pub masked_brush_ratio: f32,
    pub masked_brush_rotation_rad: f32,
    pub masked_brush_rotation_jitter: f32,
    pub masked_brush_scatter: f32,
    pub masked_brush_blend_mode: u32,
    pub masked_brush_opacity: f32,
    pub pattern_enabled: bool,
    pub pattern_scale: f32,
    pub pattern_strength: f32,
    pub pattern_mode: u32,
    pub pattern_invert: bool,
    pub color_dynamics_enabled: bool,
    pub hue_jitter: f32,
    pub saturation_jitter: f32,
    pub value_jitter: f32,
    pub is_eraser: bool,
    pub smudge_enabled: bool,
    pub smudge_rate: f32,
    pub color_rate: f32,
    pub smudge_dulling: bool,
    pub smudge_overlay: bool,
}

/// Optional borrowed texture/mask assets attached to a brush rasterization call.
#[derive(Clone, Copy, Debug, Default)]
pub struct BrushRenderAssets<'a> {
    pub masked_custom_mask: Option<(u32, u32, &'a [u8])>,
    pub pattern_raster: Option<(u32, u32, &'a [u8])>,
    pub rgba_tip: Option<(u32, u32, &'a [u32])>,
    pub extra_masks: Option<&'a [(u32, u32, Vec<u8>)]>,
    pub frame_selection_mode: u32,
}

impl BrushDrawParams {
    #[inline]
    pub fn from_preset(preset: &BrushPreset) -> Self {
        Self::from_preset_with_aa(preset, preset.antialias_level.clamp(0, 9) as u32)
    }

    #[inline]
    pub fn from_preset_with_aa(preset: &BrushPreset, antialias_level: u32) -> Self {
        Self {
            shape: preset.shape as u32,
            spacing: preset.spacing.clamp(0.02, 2.5) as f32,
            hardness: preset.hardness.clamp(0.0, 1.0) as f32,
            flow: preset.flow,
            scatter: preset.scatter.clamp(0.0, 1.0) as f32,
            random_rotation: preset.random_rotation,
            smooth_rotation: preset.smooth_rotation,
            rotation_jitter: preset.rotation_jitter as f32,
            antialias_level: antialias_level.min(9),
            hollow_enabled: preset.hollow_enabled,
            hollow_ratio: preset.hollow_ratio.clamp(0.0, 1.0) as f32,
            hollow_erase_occluded_parts: preset.hollow_erase_occluded_parts,
            snap_to_pixel: preset.snap_to_pixel,
            screentone_enabled: preset.screentone_enabled,
            screentone_spacing: preset.screentone_spacing as f32,
            screentone_dot_size: preset.screentone_dot_size as f32,
            screentone_rotation: preset.screentone_rotation as f32,
            screentone_softness: preset.screentone_softness as f32,
            screentone_shape: preset.screentone_shape as u32,
            ratio: preset.ratio.clamp(0.01, 1.0) as f32,
            hfade: preset.hfade.clamp(0.0, 1.0) as f32,
            vfade: preset.vfade.clamp(0.0, 1.0) as f32,
            spikes: preset.spikes.clamp(2, 20),
            density: preset.density.clamp(0.0, 1.0) as f32,
            randomness: preset.randomness.clamp(0.0, 1.0) as f32,
            use_auto_spacing: preset.use_auto_spacing,
            auto_spacing_coeff: preset.auto_spacing_coeff.clamp(0.05, 5.0) as f32,
            isotropic_spacing: preset.isotropic_spacing,
            paint_mode: StrokePaintMode::from_u32(preset.paint_mode),
            creamy_alpha_darken: preset.creamy_alpha_darken,
            opacity: preset.opacity.clamp(0.0, 1.0) as f32,
            blend_mode: (preset.blend_mode as u8).min(26),
            masked_brush_enabled: preset.masked_brush_enabled,
            masked_brush_shape: preset.masked_brush_shape as u32,
            masked_brush_size_scale: preset.masked_brush_size_scale.clamp(0.05, 4.0) as f32,
            masked_brush_hardness: preset.masked_brush_hardness.clamp(0.0, 1.0) as f32,
            masked_brush_ratio: preset.masked_brush_ratio.clamp(0.01, 1.0) as f32,
            masked_brush_rotation_rad: preset
                .masked_brush_rotation
                .clamp(-180.0, 180.0)
                .to_radians() as f32,
            masked_brush_rotation_jitter: preset.masked_brush_rotation_jitter.clamp(0.0, 1.0)
                as f32,
            masked_brush_scatter: preset.masked_brush_scatter.clamp(0.0, 2.0) as f32,
            masked_brush_blend_mode: preset.masked_brush_blend_mode.min(3),
            masked_brush_opacity: preset.masked_brush_opacity.clamp(0.0, 1.0) as f32,
            pattern_enabled: preset.pattern_enabled,
            pattern_scale: preset.pattern_scale.clamp(0.1, 10.0) as f32,
            pattern_strength: preset.pattern_strength.clamp(0.0, 1.0) as f32,
            pattern_mode: preset.pattern_mode.min(2),
            pattern_invert: preset.pattern_invert,
            color_dynamics_enabled: preset.color_dynamics_enabled,
            hue_jitter: preset.hue_jitter.clamp(0.0, 1.0) as f32,
            saturation_jitter: preset.saturation_jitter.clamp(0.0, 1.0) as f32,
            value_jitter: preset.value_jitter.clamp(0.0, 1.0) as f32,
            is_eraser: preset.is_eraser,
            smudge_enabled: preset.smudge_enabled,
            smudge_rate: preset.smudge_rate.clamp(0.0, 1.0) as f32,
            color_rate: preset.color_rate.clamp(0.0, 1.0) as f32,
            smudge_dulling: preset.smudge_dulling,
            smudge_overlay: preset.smudge_overlay,
        }
    }

    #[inline]
    pub fn to_render_extras<'a>(
        &self,
        alpha_lock: bool,
        effective_erase: bool,
        assets: BrushRenderAssets<'a>,
        extra_masks_slices: Option<&'a [(u32, u32, &'a [u8])]>,
    ) -> BrushRenderExtras<'a> {
        let masked_brush = if self.masked_brush_enabled {
            Some(MaskedBrushTip {
                shape: self.masked_brush_shape,
                custom_mask: assets.masked_custom_mask,
                size_scale: self.masked_brush_size_scale,
                hardness: self.masked_brush_hardness,
                ratio: self.masked_brush_ratio,
                rotation_rad: self.masked_brush_rotation_rad,
                rotation_jitter: self.masked_brush_rotation_jitter,
                scatter: self.masked_brush_scatter,
                blend_mode: self.masked_brush_blend_mode,
                opacity: self.masked_brush_opacity,
            })
        } else {
            None
        };
        let pattern = if self.pattern_enabled {
            assets
                .pattern_raster
                .map(|(width, height, gray)| PatternTexture {
                    width,
                    height,
                    gray,
                    scale: self.pattern_scale,
                    strength: self.pattern_strength,
                    mode: self.pattern_mode,
                    invert: self.pattern_invert,
                    offset_x: 0.0,
                    offset_y: 0.0,
                })
        } else {
            None
        };
        BrushRenderExtras {
            blend_mode: if effective_erase { 0 } else { self.blend_mode },
            alpha_lock,
            masked_brush,
            pattern,
            rgba_tip: if effective_erase {
                None
            } else {
                assets.rgba_tip
            },
            extra_masks: extra_masks_slices,
            frame_selection_mode: assets.frame_selection_mode,
        }
    }

    #[inline]
    pub fn softness(&self) -> f32 {
        (1.0 - self.hardness).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn is_hollow_active(&self, erase: bool) -> bool {
        !(erase || self.is_eraser) && self.hollow_enabled && self.hollow_ratio > 0.0001
    }

    #[inline]
    pub fn use_wash_mode(&self) -> bool {
        !self.snap_to_pixel && self.paint_mode == StrokePaintMode::Wash
    }
}

/// Active interactive pointer stroke session (used by `native_bridge`).
pub struct ActiveStrokeSession {
    pub layer_id: String,
    pub is_erase: bool,
    pub is_freehand_paint: bool,
    pub last_point: Point2,
    pub last_radius: f32,
    pub last_timestamp_ms: f64,
    pub(crate) pressure_source: PressureSource,
    pub prev_control_point: Point2,
    pub prev_control_radius: f32,
    pub has_curve_control: bool,
    pub custom_mask: Option<(u32, u32, Vec<u8>)>,
    pub custom_rgba_tip: Option<(u32, u32, Vec<u32>)>,
    pub custom_extra_masks: Vec<(u32, u32, Vec<u8>)>,
    pub custom_frame_selection_mode: u32,
    pub masked_custom_mask: Option<(u32, u32, Vec<u8>)>,
    pub pattern_raster: Option<(u32, u32, Vec<u8>)>,
    pub smudge_state: SmudgeStrokeState,
    pub(crate) marker: Option<Box<marker_smudge::MarkerStroke>>,
    pub(crate) liquify: Option<misa_rin_formats::preferences::LiquifyOptions>,
    /// A grab stays pinned to drag_origin. Retain the device so keyboard
    /// cancellation follows the same path as a cancelled pointer event.
    pub(crate) grab_device: Option<u32>,
    pub stroke_color_argb: u32,
    pub base_radius: f64,
    pub anchor_point: Point2,
    pub pending_start_stamp: bool,
    pub start_raw_pressure: f64,
    pub smoothed_stylus_pressure: Option<f64>,
    pub(crate) streamline: Option<crate::core_state::LiveStreamline>,
    pub pre_stroke_pixels: Option<Arc<Vec<u32>>>,
    pub scratch_stamp_points: Vec<StampPoint>,
    pub hollow_stamp_points: Vec<StampPoint>,
    pub(crate) defer_hollow: bool,
    pub brush_dynamics: BrushDynamics,
    pub speed_smoother: StrokeSpeedSmoother,
    pub scratch_dabs: Vec<BrushDab>,
    pub scratch_colors: Vec<u32>,
    pub last_tilt_x: f64,
    pub last_tilt_y: f64,
    pub last_barrel_rotation_deg: f64,
    pub last_mapped_pressure: f64,
    pub last_drawing_speed: f64,
    pub last_drawing_angle: f64,
    pub stroke_distance_px: f64,
    pub dab_index: u32,
    pub fuzzy_stroke: f64,
    pub stabilizer: StrokeStabilizer,
    pub spray_engine: SplatterSprayEngine,
    pub spray_active: bool,
    pub scatter_active: bool,
    pub spray_last_tick_ms: f64,
    pub spray_emission_accum: f64,
    pub spray_last_pressure: f64,
    pub stroke_residual: f64,
    pub drag_origin: Point2,
    pub rotate_anchor_angle: Option<f64>,
    pub selection_additive_drag: bool,
    pub selection_subtract_drag: bool,
    pub(crate) enclose_settings: Option<misa_rin_formats::preferences::EncloseFillPreferences>,
    pub(crate) cross_fill: Option<Box<misa_rin_engine::api::bucket_fill::CrossFill>>,
    pub selection_pen_erase: bool,
    pub polygon_points: Vec<Point2>,
    pub layer_drag_backup: Option<Arc<Vec<u32>>>,
    pub overflow_backup: Option<LayerOverflowBuffer>,
    pub layer_drag_dx: i32,
    pub layer_drag_dy: i32,
    pub text_drag_offset: Point2,
    pub text_drag_moved: bool,
    pub history_pushed: bool,
    pub tile_undo_active: bool,
    pub seed: u32,
    pub eyedropper_backup: Option<EyedropperCancelSnapshot>,
    pub vector_pen_backup: Option<VectorPenState>,
    pub pending_touch_action: Option<PendingTouchAction>,
    pub intersect_eraser_active: bool,
    pub intersect_eraser_points: Vec<misa_rin_engine::api::intersect_eraser::IntersectErasePoint>,
}

impl ActiveStrokeSession {
    /// These tools consume live contacts and render their own tips. They
    /// never use the pen preset to predict the virtual pressure window.
    pub(crate) fn uses_direct_input(&self) -> bool {
        self.marker.is_some() || self.liquify.is_some() || self.spray_active || self.scatter_active
    }

    /// Hollow rendering restores and repaints the whole stroke. Between two
    /// observable frames, only the last pair of outer/inner passes survives.
    /// A nested span leaves the flush to the preview or release that owns it.
    pub(crate) fn begin_hollow_batch(&mut self, params: BrushDrawParams) -> Option<usize> {
        if self.defer_hollow || !self.tile_undo_active || !params.is_hollow_active(self.is_erase) {
            return None;
        }
        self.defer_hollow = true;
        Some(self.hollow_stamp_points.len())
    }

    #[inline]
    pub fn brush_assets(&self) -> BrushRenderAssets<'_> {
        BrushRenderAssets {
            masked_custom_mask: self
                .masked_custom_mask
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            pattern_raster: self
                .pattern_raster
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            rgba_tip: self
                .custom_rgba_tip
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            extra_masks: (!self.custom_extra_masks.is_empty())
                .then_some(self.custom_extra_masks.as_slice()),
            frame_selection_mode: self.custom_frame_selection_mode,
        }
    }
}

pub fn default_spray_settings(size: f64) -> SplatterSpraySettings {
    SplatterSpraySettings {
        diameter: size.clamp(1.0, 5000.0),
        ..SplatterSpraySettings::default()
    }
}

// =============================================================================
// Symmetry Painting Geometry Helpers
// =============================================================================

/// Return all transformed symmetry points `[original, replica_1, ...]` for `pt`.
pub fn symmetry_transform_points(pt: Point2, sym: &SymmetryState) -> Vec<Point2> {
    if !sym.enabled || sym.mode == SymmetryMode::Off {
        return vec![pt];
    }
    let ax = sym.axis_x;
    let ay = sym.axis_y;
    match sym.mode {
        SymmetryMode::Off => vec![pt],
        SymmetryMode::Vertical => vec![pt, Point2::new(2.0 * ax - pt.x, pt.y)],
        SymmetryMode::Horizontal => vec![pt, Point2::new(pt.x, 2.0 * ay - pt.y)],
        SymmetryMode::Both => vec![
            pt,
            Point2::new(2.0 * ax - pt.x, pt.y),
            Point2::new(pt.x, 2.0 * ay - pt.y),
            Point2::new(2.0 * ax - pt.x, 2.0 * ay - pt.y),
        ],
        SymmetryMode::Radial => {
            let n = sym.radial_count.clamp(2, 16) as usize;
            let mut out = Vec::with_capacity(n);
            out.push(pt);
            let dx = pt.x - ax;
            let dy = pt.y - ay;
            let step = std::f64::consts::TAU / (n as f64);
            for k in 1..n {
                let (s, c) = (step * (k as f64)).sin_cos();
                out.push(Point2::new(ax + dx * c - dy * s, ay + dx * s + dy * c));
            }
            out
        }
    }
}

/// Return the extra (non-original) symmetry copies `(x, y, rot_sin, rot_cos)` for a dab/stamp.
#[inline]
pub fn symmetry_extra_copies_with_rot(
    x: f32,
    y: f32,
    rot_sin: f32,
    rot_cos: f32,
    sym: &SymmetryState,
) -> Vec<(f32, f32, f32, f32)> {
    if !sym.enabled || sym.mode == SymmetryMode::Off {
        return Vec::new();
    }
    let ax = sym.axis_x as f32;
    let ay = sym.axis_y as f32;
    match sym.mode {
        SymmetryMode::Off => Vec::new(),
        SymmetryMode::Vertical => vec![(2.0 * ax - x, y, -rot_sin, rot_cos)],
        SymmetryMode::Horizontal => vec![(x, 2.0 * ay - y, -rot_sin, rot_cos)],
        SymmetryMode::Both => vec![
            (2.0 * ax - x, y, -rot_sin, rot_cos),
            (x, 2.0 * ay - y, -rot_sin, rot_cos),
            (2.0 * ax - x, 2.0 * ay - y, -rot_sin, -rot_cos),
        ],
        SymmetryMode::Radial => {
            let n = sym.radial_count.clamp(2, 16) as usize;
            let mut out = Vec::with_capacity(n.saturating_sub(1));
            let dx = x - ax;
            let dy = y - ay;
            let step = std::f64::consts::TAU / (n as f64);
            for k in 1..n {
                let (s64, c64) = (step * (k as f64)).sin_cos();
                let s = s64 as f32;
                let c = c64 as f32;
                let nx = ax + dx * c - dy * s;
                let ny = ay + dx * s + dy * c;
                let n_sin = rot_sin * c + rot_cos * s;
                let n_cos = rot_cos * c - rot_sin * s;
                out.push((nx, ny, n_sin, n_cos));
            }
            out
        }
    }
}

/// Expand a batch of `BrushDab`s (and optional per-dab HSV colors) across all active symmetry axes
/// so every copy composites together in a single Wash/BuildUp pass under one `StrokeTileRecorder`.
pub fn expand_brush_dabs_with_symmetry(
    dabs: &[BrushDab],
    dab_colors: Option<&[u32]>,
    sym: &SymmetryState,
) -> (Vec<BrushDab>, Option<Vec<u32>>) {
    let copies_per_dab = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_dab <= 1 {
        return (dabs.to_vec(), dab_colors.map(|c| c.to_vec()));
    }
    let mut out_dabs = Vec::with_capacity(dabs.len() * copies_per_dab);
    let mut out_colors = dab_colors.map(|_| Vec::with_capacity(dabs.len() * copies_per_dab));
    for (idx, d) in dabs.iter().enumerate() {
        out_dabs.push(*d);
        let col = dab_colors.and_then(|cs| cs.get(idx).copied());
        if let (Some(oc), Some(c)) = (out_colors.as_mut(), col) {
            oc.push(c);
        }
        for (nx, ny, n_sin, n_cos) in
            symmetry_extra_copies_with_rot(d.x, d.y, d.rot_sin, d.rot_cos, sym)
        {
            out_dabs.push(BrushDab {
                x: nx,
                y: ny,
                rot_sin: n_sin,
                rot_cos: n_cos,
                ..*d
            });
            if let (Some(oc), Some(c)) = (out_colors.as_mut(), col) {
                oc.push(c);
            }
        }
    }
    (out_dabs, out_colors)
}

/// Expand a batch of `StampPoint`s across all active symmetry axes.
pub fn expand_stamp_points_with_symmetry(
    points: &[StampPoint],
    sym: &SymmetryState,
) -> Vec<StampPoint> {
    let copies_per_pt = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_pt <= 1 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * copies_per_pt);
    for p in points {
        out.push(*p);
        for (nx, ny, n_sin, n_cos) in
            symmetry_extra_copies_with_rot(p.x, p.y, p.rot_sin, p.rot_cos, sym)
        {
            out.push(StampPoint {
                x: nx,
                y: ny,
                rot_sin: n_sin,
                rot_cos: n_cos,
                ..*p
            });
        }
    }
    out
}

/// Expand packed spray particle tuples `(x, y, r, opacity)` across all active symmetry axes.
pub fn expand_spray_particles_with_symmetry(points: &[f32], sym: &SymmetryState) -> Vec<f32> {
    let copies_per_pt = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_pt <= 1 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * copies_per_pt);
    for chunk in points.chunks_exact(4) {
        let (x, y, r, op) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        out.extend_from_slice(&[x, y, r, op]);
        for (nx, ny, _, _) in symmetry_extra_copies_with_rot(x, y, 0.0, 1.0, sym) {
            out.extend_from_slice(&[nx, ny, r, op]);
        }
    }
    out
}

pub fn expand_scatter_particles_with_symmetry(
    particles: &[misa_rin_engine::api::spray_scatter::ScatterParticle],
    sym: &SymmetryState,
) -> Vec<misa_rin_engine::api::spray_scatter::ScatterParticle> {
    let copies_per_pt = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_pt <= 1 {
        return particles.to_vec();
    }
    let mut out = Vec::with_capacity(particles.len() * copies_per_pt);
    for &p in particles {
        out.push(p);
        let (sin_r, cos_r) = p.rotation_rad.sin_cos();
        for (nx, ny, nsin, ncos) in symmetry_extra_copies_with_rot(p.x, p.y, sin_r, cos_r, sym) {
            let mut copy = p;
            copy.x = nx;
            copy.y = ny;
            copy.rotation_rad = nsin.atan2(ncos);
            out.push(copy);
        }
    }
    out
}

/// Generate overlay guide line segments `(x0, y0, x1, y1)` clipped/extended to canvas bounds.
pub fn symmetry_guide_lines(
    sym: &SymmetryState,
    canvas_w: f64,
    canvas_h: f64,
) -> Vec<(f64, f64, f64, f64)> {
    if !sym.enabled || !sym.visible || sym.mode == SymmetryMode::Off {
        return Vec::new();
    }
    let w = canvas_w.max(1.0);
    let h = canvas_h.max(1.0);
    let ax = sym.axis_x;
    let ay = sym.axis_y;
    match sym.mode {
        SymmetryMode::Off => Vec::new(),
        SymmetryMode::Vertical => vec![(ax, 0.0, ax, h)],
        SymmetryMode::Horizontal => vec![(0.0, ay, w, ay)],
        SymmetryMode::Both => vec![(ax, 0.0, ax, h), (0.0, ay, w, ay)],
        SymmetryMode::Radial => {
            let n = sym.radial_count.clamp(2, 16) as usize;
            let mut lines = Vec::with_capacity(n);
            let fallback_len = w.hypot(h) + ax.abs() + ay.abs();
            let inside_box = ax >= 0.0 && ax <= w && ay >= 0.0 && ay <= h;
            let step = std::f64::consts::TAU / (n as f64);
            for k in 0..n {
                let angle = -std::f64::consts::FRAC_PI_2 + step * (k as f64);
                let (dy, dx) = angle.sin_cos();
                let t_hit = if inside_box {
                    let mut t_min = f64::INFINITY;
                    if dx > 1e-9 {
                        t_min = t_min.min((w - ax) / dx);
                    } else if dx < -1e-9 {
                        t_min = t_min.min((0.0 - ax) / dx);
                    }
                    if dy > 1e-9 {
                        t_min = t_min.min((h - ay) / dy);
                    } else if dy < -1e-9 {
                        t_min = t_min.min((0.0 - ay) / dy);
                    }
                    if t_min.is_finite() && t_min >= 0.0 {
                        t_min
                    } else {
                        fallback_len
                    }
                } else {
                    fallback_len
                };
                lines.push((ax, ay, ax + dx * t_hit, ay + dy * t_hit));
            }
            lines
        }
    }
}
