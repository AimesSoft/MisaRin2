//! Live interactive Color Range selection session on `LiveDocument` and Magic Wand
//! "Select Similar Color (with automatic fringe inclusion)" integration.

use super::{LiveDocument, SelectionContours, div_255_round};
use crate::mem_images;
use bern::media::MediaSource;
use misa_rin_creative::Point2;
use misa_rin_engine::api::color_range_select::{
    ColorRangeMode, ColorRangeParams, ColorRangeSample, compute_color_range_mask,
    extract_selection_dominant_sample, render_color_range_thumbnail,
    select_similar_color_with_fringe,
};
use misa_rin_engine::api::selection_path::selection_path_vertices_from_mask;
use misa_rin_protocol::misarin::{
    ColorRangeEyedropperMode, ColorRangePreviewMode, ColorRangeSelectMode, ColorRangeSessionState,
    ColorRangeThumbView,
};
use std::sync::Arc;

const COLOR_RANGE_PREVIEW_SLOT: &str = "color_range_preview";
const COLOR_RANGE_THUMB_MAX_W: u32 = 316;
const COLOR_RANGE_THUMB_MAX_H: u32 = 164;
const MAX_COLOR_SAMPLES: usize = 64;

pub(crate) struct ColorRangeRuntime {
    pub composite_argb: Arc<Vec<u32>>,
    pub width: u32,
    pub height: u32,
    pub select_mode: ColorRangeSelectMode,
    pub eyedropper_mode: ColorRangeEyedropperMode,
    pub fuzziness: u16,
    pub localized_clusters: bool,
    pub localized_range: u8,
    pub range_min: u8,
    pub range_max: u8,
    pub invert: bool,
    pub preview_mode: ColorRangePreviewMode,
    pub thumb_view: ColorRangeThumbView,
    pub samples: Vec<ColorRangeSample>,
    pub exclusions: Vec<ColorRangeSample>,
    pub preview_mask: Arc<Vec<u8>>,
    pub preview_contours: Arc<SelectionContours>,
    pub preview_url: MediaSource,
    pub selected_percent: i64,
    pub active_drag_mode: Option<ColorRangeEyedropperMode>,
    pub last_drag_argb: Option<u32>,
}

fn to_engine_mode(mode: &ColorRangeSelectMode) -> ColorRangeMode {
    match mode {
        ColorRangeSelectMode::SampledColors => ColorRangeMode::SampledColors,
        ColorRangeSelectMode::Reds => ColorRangeMode::Reds,
        ColorRangeSelectMode::Yellows => ColorRangeMode::Yellows,
        ColorRangeSelectMode::Greens => ColorRangeMode::Greens,
        ColorRangeSelectMode::Cyans => ColorRangeMode::Cyans,
        ColorRangeSelectMode::Blues => ColorRangeMode::Blues,
        ColorRangeSelectMode::Magentas => ColorRangeMode::Magentas,
        ColorRangeSelectMode::Highlights => ColorRangeMode::Highlights,
        ColorRangeSelectMode::Midtones => ColorRangeMode::Midtones,
        ColorRangeSelectMode::Shadows => ColorRangeMode::Shadows,
        ColorRangeSelectMode::SkinTones => ColorRangeMode::SkinTones,
    }
}

fn format_sample_hex(argb: u32) -> String {
    if (argb >> 24) & 0xff == 0 {
        return "TRANSPARENT".to_string();
    }
    format!(
        "#{:02X}{:02X}{:02X}",
        (argb >> 16) & 0xff,
        (argb >> 8) & 0xff,
        argb & 0xff
    )
}

#[inline]
fn argb_max_diff(a: u32, b: u32) -> u8 {
    let da = ((a >> 24) & 0xff).abs_diff((b >> 24) & 0xff);
    let dr = ((a >> 16) & 0xff).abs_diff((b >> 16) & 0xff);
    let dg = ((a >> 8) & 0xff).abs_diff((b >> 8) & 0xff);
    let db = (a & 0xff).abs_diff(b & 0xff);
    da.max(dr).max(dg).max(db) as u8
}

/// Extract marching-ant contour polygons using PS-standard 50% threshold (`>= 128`)
/// when soft coverage reaches >= 50%, falling back to `> 0` for faint selections.
pub(crate) fn ant_polygons_from_soft_mask(mask: &[u8], width: u32) -> Arc<SelectionContours> {
    if width == 0 || mask.is_empty() {
        return Arc::default();
    }
    ant_polygons_in_rect(
        mask,
        width,
        (0, 0, width, (mask.len() / width as usize) as u32),
    )
}

/// Trace only the projected rectangle during a drag. Tracing uses local
/// grid vertices, but the cached result must remain in canvas coordinates.
pub(super) fn ant_polygons_in_rect(
    mask: &[u8],
    width: u32,
    (x, y, r, b): (u32, u32, u32, u32),
) -> Arc<SelectionContours> {
    if x >= r || y >= b || r > width || b as usize * width as usize > mask.len() {
        return Arc::default();
    }
    let mut thresholded = Vec::with_capacity((r - x) as usize * (b - y) as usize);
    for row in y..b {
        let i = row as usize * width as usize;
        thresholded.extend_from_slice(&mask[i + x as usize..i + r as usize]);
    }
    let has_half = thresholded.iter().any(|&v| v >= 128);
    if has_half {
        for v in &mut thresholded {
            *v = if *v >= 128 { 255 } else { 0 };
        }
    }
    let verts = selection_path_vertices_from_mask(thresholded, (r - x) as i32);
    let mut polygons = Vec::new();
    let mut current = Vec::new();
    for pair in verts.chunks_exact(2) {
        if pair[0] == u32::MAX && pair[1] == u32::MAX {
            if !current.is_empty() {
                polygons.push(std::mem::take(&mut current));
            }
        } else {
            current.push([pair[0] + x, pair[1] + y]);
        }
    }
    if !current.is_empty() {
        polygons.push(current);
    }
    SelectionContours::new(polygons, if has_half { 128 } else { 1 })
}

impl ColorRangeRuntime {
    fn recompute_mask(&mut self) {
        let params = ColorRangeParams {
            mode: to_engine_mode(&self.select_mode),
            fuzziness: self.fuzziness,
            localized_clusters: self.localized_clusters,
            localized_range: self.localized_range,
            range_min: self.range_min,
            range_max: self.range_max,
            invert: self.invert,
            samples: self.samples.clone(),
            exclusions: self.exclusions.clone(),
        };
        let mask = compute_color_range_mask(self.width, self.height, &self.composite_argb, &params);
        let selected_sum: u64 = mask.iter().map(|&v| v as u64).sum();
        let denom = (mask.len() as u64).saturating_mul(255).max(1);
        self.selected_percent = ((selected_sum * 100 + denom / 2) / denom).min(100) as i64;
        self.preview_contours = if self.preview_mode == ColorRangePreviewMode::None {
            ant_polygons_from_soft_mask(&mask, self.width)
        } else {
            Arc::default()
        };
        self.preview_mask = Arc::new(mask);
        self.refresh_thumbnail();
    }

    fn refresh_thumbnail(&mut self) {
        let show_selection = self.thumb_view == ColorRangeThumbView::Selection;
        let (rgba, tw, th) = render_color_range_thumbnail(
            self.width,
            self.height,
            &self.composite_argb,
            &self.preview_mask,
            show_selection,
            COLOR_RANGE_THUMB_MAX_W,
            COLOR_RANGE_THUMB_MAX_H,
        );
        self.preview_url = mem_images::put_rgba(COLOR_RANGE_PREVIEW_SLOT, &rgba, tw, th);
    }

    pub(crate) fn to_protocol_state(&self) -> ColorRangeSessionState {
        let active_sample_hex = self
            .samples
            .last()
            .map(|s| format_sample_hex(s.argb))
            .unwrap_or_default();
        ColorRangeSessionState {
            active: true,
            select_mode: self.select_mode.clone(),
            eyedropper_mode: self.eyedropper_mode.clone(),
            fuzziness: self.fuzziness as i64,
            localized_clusters: self.localized_clusters,
            localized_range: self.localized_range as i64,
            range_min: self.range_min as i64,
            range_max: self.range_max as i64,
            invert: self.invert,
            preview_mode: self.preview_mode.clone(),
            thumb_view: self.thumb_view.clone(),
            preview_url: self.preview_url.clone(),
            sample_count: self.samples.len() as i64,
            subtract_count: self.exclusions.len() as i64,
            active_sample_hex,
            selected_percent: self.selected_percent,
        }
    }
}

pub(crate) fn empty_color_range_state() -> ColorRangeSessionState {
    ColorRangeSessionState {
        active: false,
        select_mode: ColorRangeSelectMode::SampledColors,
        eyedropper_mode: ColorRangeEyedropperMode::Sample,
        fuzziness: 40,
        localized_clusters: false,
        localized_range: 100,
        range_min: 105,
        range_max: 150,
        invert: false,
        preview_mode: ColorRangePreviewMode::QuickMask,
        thumb_view: ColorRangeThumbView::Selection,
        preview_url: mem_images::blank_placeholder(),
        sample_count: 0,
        subtract_count: 0,
        active_sample_hex: String::new(),
        selected_percent: 0,
    }
}

impl LiveDocument {
    /// Start or reset an interactive Color Range selection session on this document.
    pub fn begin_color_range_selection(&mut self, primary_color: u32) {
        let comp = Arc::new(self.composite_argb());
        let initial_sample = self
            .selection_mask
            .as_deref()
            .and_then(|mask| {
                extract_selection_dominant_sample(self.width, self.height, &comp, mask)
            })
            .unwrap_or_else(|| ColorRangeSample {
                argb: 0xFF00_0000 | (primary_color & 0x00FF_FFFF),
                x: self.width as f32 * 0.5,
                y: self.height as f32 * 0.5,
            });

        let mut rt = ColorRangeRuntime {
            composite_argb: comp,
            width: self.width,
            height: self.height,
            select_mode: ColorRangeSelectMode::SampledColors,
            eyedropper_mode: ColorRangeEyedropperMode::Sample,
            fuzziness: 40,
            localized_clusters: false,
            localized_range: 100,
            range_min: 105,
            range_max: 150,
            invert: false,
            preview_mode: ColorRangePreviewMode::QuickMask,
            thumb_view: ColorRangeThumbView::Selection,
            samples: vec![initial_sample],
            exclusions: Vec::new(),
            preview_mask: Arc::new(Vec::new()),
            preview_contours: Arc::default(),
            preview_url: mem_images::blank_placeholder(),
            selected_percent: 0,
            active_drag_mode: None,
            last_drag_argb: None,
        };
        rt.recompute_mask();
        self.color_range = Some(rt);
        self.mark_selection_present_dirty((0, 0, self.width, self.height));
        self.mark_overlay_changed();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_color_range_selection(
        &mut self,
        select_mode: ColorRangeSelectMode,
        eyedropper_mode: ColorRangeEyedropperMode,
        fuzziness: i64,
        localized_clusters: bool,
        localized_range: i64,
        range_min: i64,
        range_max: i64,
        invert: bool,
        preview_mode: ColorRangePreviewMode,
        thumb_view: ColorRangeThumbView,
    ) -> bool {
        let Some(rt) = self.color_range.as_mut() else {
            return false;
        };
        let mode_changed = rt.select_mode != select_mode;
        let max_fuzz = match select_mode {
            ColorRangeSelectMode::Highlights
            | ColorRangeSelectMode::Midtones
            | ColorRangeSelectMode::Shadows => 100u16,
            _ => 200u16,
        };
        let mut next_fuzz = fuzziness.clamp(0, max_fuzz as i64) as u16;
        let mut next_min = range_min.clamp(0, 255) as u8;
        let mut next_max = range_max.clamp(0, 255) as u8;
        if mode_changed {
            match select_mode {
                ColorRangeSelectMode::Highlights => {
                    next_min = 190;
                    next_fuzz = 20;
                }
                ColorRangeSelectMode::Shadows => {
                    next_max = 65;
                    next_fuzz = 20;
                }
                ColorRangeSelectMode::Midtones => {
                    next_min = 105;
                    next_max = 150;
                    next_fuzz = 40;
                }
                ColorRangeSelectMode::SampledColors | ColorRangeSelectMode::SkinTones => {
                    next_fuzz = 40;
                }
                _ => {}
            }
        } else if select_mode == ColorRangeSelectMode::Midtones && next_min > next_max {
            std::mem::swap(&mut next_min, &mut next_max);
        }
        let next_loc_range = localized_range.clamp(0, 100) as u8;

        let mask_dirty = mode_changed
            || rt.fuzziness != next_fuzz
            || rt.localized_clusters != localized_clusters
            || rt.localized_range != next_loc_range
            || rt.range_min != next_min
            || rt.range_max != next_max
            || rt.invert != invert;
        let preview_changed = rt.preview_mode != preview_mode;
        let thumb_changed = rt.thumb_view != thumb_view;

        rt.select_mode = select_mode;
        rt.eyedropper_mode = eyedropper_mode;
        rt.fuzziness = next_fuzz;
        rt.localized_clusters = localized_clusters;
        rt.localized_range = next_loc_range;
        rt.range_min = next_min;
        rt.range_max = next_max;
        rt.invert = invert;
        rt.preview_mode = preview_mode;
        rt.thumb_view = thumb_view;

        if mask_dirty {
            rt.recompute_mask();
        } else {
            if preview_changed {
                rt.preview_contours = if rt.preview_mode == ColorRangePreviewMode::None {
                    ant_polygons_from_soft_mask(&rt.preview_mask, rt.width)
                } else {
                    Arc::default()
                };
            }
            if thumb_changed {
                rt.refresh_thumbnail();
            }
        }

        if mask_dirty || preview_changed {
            let (w, h) = (self.width, self.height);
            self.mark_selection_present_dirty((0, 0, w, h));
            self.mark_overlay_changed();
        }
        true
    }

    /// Sample canvas color at `pos` while the Color Range dialog is open.
    pub fn color_range_sample_at(
        &mut self,
        pos: Point2,
        mode: ColorRangeEyedropperMode,
        is_drag: bool,
    ) -> bool {
        let Some(rt) = self.color_range.as_mut() else {
            return false;
        };
        let x = pos.x.floor() as i32;
        let y = pos.y.floor() as i32;
        if x < 0 || y < 0 || x >= rt.width as i32 || y >= rt.height as i32 {
            return false;
        }
        let idx = (y as usize) * (rt.width as usize) + (x as usize);
        let Some(&argb) = rt.composite_argb.get(idx) else {
            return false;
        };
        if is_drag && rt.last_drag_argb == Some(argb) && !rt.localized_clusters {
            return false;
        }
        rt.last_drag_argb = Some(argb);

        if rt.select_mode != ColorRangeSelectMode::SampledColors {
            rt.select_mode = ColorRangeSelectMode::SampledColors;
        }

        let sample = ColorRangeSample {
            argb,
            x: x as f32,
            y: y as f32,
        };
        match mode {
            ColorRangeEyedropperMode::Sample => {
                rt.samples.clear();
                rt.samples.push(sample);
                rt.exclusions.clear();
            }
            ColorRangeEyedropperMode::Add => {
                rt.exclusions.retain(|e| argb_max_diff(e.argb, argb) > 10);
                let duplicate = !rt.localized_clusters
                    && rt.samples.iter().any(|s| argb_max_diff(s.argb, argb) <= 4);
                if !duplicate {
                    if rt.samples.len() >= MAX_COLOR_SAMPLES {
                        rt.samples.remove(0);
                    }
                    rt.samples.push(sample);
                }
            }
            ColorRangeEyedropperMode::Subtract => {
                let duplicate = !rt.localized_clusters
                    && rt
                        .exclusions
                        .iter()
                        .any(|s| argb_max_diff(s.argb, argb) <= 4);
                if !duplicate {
                    if rt.exclusions.len() >= MAX_COLOR_SAMPLES {
                        rt.exclusions.remove(0);
                    }
                    rt.exclusions.push(sample);
                }
            }
        }

        rt.recompute_mask();
        let (w, h) = (self.width, self.height);
        self.mark_selection_present_dirty((0, 0, w, h));
        self.mark_overlay_changed();
        true
    }

    pub fn commit_color_range_selection(&mut self, history_limit: usize) -> bool {
        let Some(rt) = self.color_range.take() else {
            return false;
        };
        let has_any = rt.preview_mask.iter().any(|&v| v != 0);
        let before = self.selection_mask.clone();
        self.push_selection_undo(before, history_limit);
        self.set_selection_mask_arc(if has_any { Some(rt.preview_mask) } else { None });
        self.mark_selection_present_dirty((0, 0, self.width, self.height));
        self.mark_overlay_changed();
        true
    }

    pub fn cancel_color_range_selection(&mut self) -> bool {
        if self.color_range.take().is_none() {
            return false;
        }
        self.mark_selection_present_dirty((0, 0, self.width, self.height));
        self.mark_overlay_changed();
        true
    }

    pub fn color_range_session_state(&self) -> ColorRangeSessionState {
        self.color_range
            .as_ref()
            .map(ColorRangeRuntime::to_protocol_state)
            .unwrap_or_else(empty_color_range_state)
    }

    /// Magic Wand quick action: select all canvas regions matching the current selection's color(s),
    /// automatically including anti-aliased / feathered fringes (毛边).
    pub fn apply_select_similar_color_with_fringe(
        &mut self,
        tolerance: u8,
        history_limit: usize,
    ) -> bool {
        let Some(current_mask) = self.selection_mask.as_deref() else {
            return false;
        };
        let comp = self.composite_argb();
        let Some(next_mask) = select_similar_color_with_fringe(
            self.width,
            self.height,
            &comp,
            current_mask,
            tolerance,
        ) else {
            return false;
        };
        let before = self.selection_mask.clone();
        self.push_selection_undo(before, history_limit);
        self.set_selection_mask_owned(Some(next_mask));
        self.mark_overlay_changed();
        true
    }

    /// Render the live Color Range preview mode onto the canvas display buffer without
    /// mutating the underlying document composite pixels.
    pub(crate) fn render_color_range_preview<const BGRA: bool>(
        &self,
        output: &mut [u8],
        x: u32,
        y: u32,
        w: u32,
    ) {
        let Some(rt) = self.color_range.as_ref() else {
            return;
        };
        if rt.preview_mode == ColorRangePreviewMode::None
            || w == 0
            || rt.preview_mask.len() != self.width as usize * self.height as usize
        {
            return;
        }
        let mask = rt.preview_mask.as_slice();
        let stride = self.width as usize;
        let mirror = self.mirror_preview;
        let start = if mirror { self.width - x - w } else { x } as usize;
        let row_width = w as usize;

        for (row, dst) in output.chunks_exact_mut(row_width * 4).enumerate() {
            let first = (y as usize + row) * stride + start;
            let coverage = &mask[first..first + row_width];
            for (col, px) in dst.chunks_exact_mut(4).enumerate() {
                let src = if mirror { row_width - 1 - col } else { col };
                let m = coverage[src] as u32;
                match rt.preview_mode {
                    ColorRangePreviewMode::None => {}
                    ColorRangePreviewMode::Grayscale => {
                        let g = m as u8;
                        px[0] = g;
                        px[1] = g;
                        px[2] = g;
                        px[3] = 255;
                    }
                    ColorRangePreviewMode::BlackMatte => {
                        if BGRA {
                            // Input is premultiplied BGRA -> composited over black is already px[0..3]!
                            px[0] = div_255_round(px[0] as u32 * m) as u8;
                            px[1] = div_255_round(px[1] as u32 * m) as u8;
                            px[2] = div_255_round(px[2] as u32 * m) as u8;
                            px[3] = 255;
                        } else {
                            // Input is straight RGBA -> composite over black first, then multiply by m
                            let pa = px[3] as u32;
                            let r_blk = div_255_round(px[0] as u32 * pa);
                            let g_blk = div_255_round(px[1] as u32 * pa);
                            let b_blk = div_255_round(px[2] as u32 * pa);
                            px[0] = div_255_round(r_blk * m) as u8;
                            px[1] = div_255_round(g_blk * m) as u8;
                            px[2] = div_255_round(b_blk * m) as u8;
                            px[3] = 255;
                        }
                    }
                    ColorRangePreviewMode::WhiteMatte => {
                        let inv_m = 255 - m;
                        if BGRA {
                            // Premultiplied BGRA over white: c_w = c_premul + (255 - a)
                            let inv_a = 255 - px[3] as u32;
                            let b_w = (px[0] as u32 + inv_a).min(255);
                            let g_w = (px[1] as u32 + inv_a).min(255);
                            let r_w = (px[2] as u32 + inv_a).min(255);
                            px[0] = div_255_round(b_w * m + 255 * inv_m) as u8;
                            px[1] = div_255_round(g_w * m + 255 * inv_m) as u8;
                            px[2] = div_255_round(r_w * m + 255 * inv_m) as u8;
                            px[3] = 255;
                        } else {
                            let pa = px[3] as u32;
                            let inv_a = 255 - pa;
                            let r_w = div_255_round(px[0] as u32 * pa + 255 * inv_a);
                            let g_w = div_255_round(px[1] as u32 * pa + 255 * inv_a);
                            let b_w = div_255_round(px[2] as u32 * pa + 255 * inv_a);
                            px[0] = div_255_round(r_w * m + 255 * inv_m) as u8;
                            px[1] = div_255_round(g_w * m + 255 * inv_m) as u8;
                            px[2] = div_255_round(b_w * m + 255 * inv_m) as u8;
                            px[3] = 255;
                        }
                    }
                    ColorRangePreviewMode::QuickMask => {
                        // Photoshop Quick Mask: unselected area (255 - m) tinted semi-transparent red
                        let a = div_255_round((255 - m) * 140);
                        if a == 0 {
                            continue;
                        }
                        if BGRA {
                            // Premultiplied red (#E62828 -> BGRA [40, 40, 230, 255]) over premultiplied dst
                            for (c, color) in px.iter_mut().zip([40u32, 40, 230, 255]) {
                                *c = div_255_round(color * a + *c as u32 * (255 - a)) as u8;
                            }
                        } else {
                            let dst_argb = u32::from_be_bytes([px[3], px[0], px[1], px[2]]);
                            let out =
                                super::blend_normal_fast_argb(dst_argb, (a << 24) | 0x00E6_2828);
                            px.copy_from_slice(&out.rotate_left(8).to_be_bytes());
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::MisaRinEngine;
    use crate::core_state::{MOD_ALT, MOD_SHIFT, POINTER_DOWN, POINTER_UP};
    use misa_rin_protocol::misarin::{
        ColorRangeEyedropperMode, ColorRangePreviewMode, ColorRangeSelectMode, ColorRangeThumbView,
        CanvasCommands, WorkspaceCommands,
    };

    fn argb(r: u8, g: u8, b: u8, a: u8) -> u32 {
        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    #[test]
    fn color_range_session_canvas_sampling_preview_and_commit_undo() {
        let dir =
            std::env::temp_dir().join(format!("misarin-color-range-test-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine
            .new_canvas_with_options("cr".into(), 12, 8, 0)
            .unwrap();
        let shared = engine.shared_core();

        let red = argb(230, 40, 40, 255);
        let blue = argb(40, 90, 230, 255);
        let green = argb(40, 200, 70, 255);
        {
            let mut core = shared.lock().unwrap();
            let doc = core.active_doc_mut();
            let pixels = doc.layers[0].pixels_mut();
            for y in 0..8usize {
                for x in 0..12usize {
                    pixels[y * 12 + x] = if x < 4 {
                        red
                    } else if x < 8 {
                        blue
                    } else {
                        green
                    };
                }
            }
            doc.mark_changed(true);
        }

        // Open Color Range dialog session
        engine.begin_color_range_selection().unwrap();
        {
            let core = shared.lock().unwrap();
            let st = core.active_doc().color_range_session_state();
            assert!(st.active);
            assert_eq!(st.preview_mode, ColorRangePreviewMode::QuickMask);
        }

        // Sample red at (1, 1) via canvas pointer click
        {
            let mut core = shared.lock().unwrap();
            core.handle_pointer_event(POINTER_DOWN, 1.0, 1.0, 1.0, 0.0, 0.0, 0, 0, 0.0);
            core.handle_pointer_event(POINTER_UP, 1.0, 1.0, 0.0, 0.0, 0.0, 0, 0, 10.0);
            let cr = core.active_doc().color_range.as_ref().unwrap();
            assert_eq!(cr.preview_mask[1 * 12 + 1], 255);
            assert_eq!(cr.preview_mask[1 * 12 + 5], 0);
            assert_eq!(cr.preview_mask[1 * 12 + 10], 0);
        }

        // Shift+click blue at (5, 1) to add to sample
        {
            let mut core = shared.lock().unwrap();
            core.handle_pointer_event(POINTER_DOWN, 5.0, 1.0, 1.0, 0.0, 0.0, 0, MOD_SHIFT, 20.0);
            core.handle_pointer_event(POINTER_UP, 5.0, 1.0, 0.0, 0.0, 0.0, 0, MOD_SHIFT, 30.0);
            let cr = core.active_doc().color_range.as_ref().unwrap();
            assert_eq!(cr.preview_mask[1 * 12 + 1], 255);
            assert_eq!(cr.preview_mask[1 * 12 + 5], 255);
            assert_eq!(cr.preview_mask[1 * 12 + 10], 0);
        }

        // Alt+click blue at (5, 1) to subtract from sample
        {
            let mut core = shared.lock().unwrap();
            core.handle_pointer_event(POINTER_DOWN, 5.0, 1.0, 1.0, 0.0, 0.0, 0, MOD_ALT, 40.0);
            core.handle_pointer_event(POINTER_UP, 5.0, 1.0, 0.0, 0.0, 0.0, 0, MOD_ALT, 50.0);
            let cr = core.active_doc().color_range.as_ref().unwrap();
            assert_eq!(cr.preview_mask[1 * 12 + 1], 255);
            assert_eq!(cr.preview_mask[1 * 12 + 5], 0);
        }

        // Switch preview mode to Grayscale and verify canvas display is tinted without mutating composite
        engine
            .update_color_range_selection(
                ColorRangeSelectMode::SampledColors,
                ColorRangeEyedropperMode::Sample,
                40,
                false,
                100,
                105,
                150,
                false,
                ColorRangePreviewMode::Grayscale,
                ColorRangeThumbView::Selection,
            )
            .unwrap();
        {
            let mut core = shared.lock().unwrap();
            let mut rgba = vec![0u8; 12 * 8 * 4];
            core.write_canvas_rgba(&mut rgba);
            // Selected red pixel at (1, 1) renders as white (255,255,255,255) in Grayscale preview
            let sel_off = (1 * 12 + 1) * 4;
            assert_eq!(&rgba[sel_off..sel_off + 4], &[255, 255, 255, 255]);
            // Unselected green pixel at (10, 1) renders as black (0,0,0,255)
            let unsel_off = (1 * 12 + 10) * 4;
            assert_eq!(&rgba[unsel_off..unsel_off + 4], &[0, 0, 0, 255]);
            // Underlying document composite stays untouched!
            assert_eq!(core.active_doc().sample_eyedropper_argb(1, 1, false), red);
        }

        // Commit selection & verify undo restores empty selection
        engine.commit_color_range_selection().unwrap();
        {
            let core = shared.lock().unwrap();
            assert!(core.active_doc().color_range.is_none());
            let mask = core.active_doc().selection_mask.as_deref().unwrap();
            assert_eq!(mask[1 * 12 + 1], 255);
            assert_eq!(mask[1 * 12 + 10], 0);
        }
        engine.undo().unwrap();
        {
            let core = shared.lock().unwrap();
            assert!(core.active_doc().selection_mask.is_none());
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn magic_wand_select_similar_color_with_fringe_command_end_to_end() {
        let dir =
            std::env::temp_dir().join(format!("misarin-wand-similar-test-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine
            .new_canvas_with_options("wand".into(), 16, 8, 0)
            .unwrap();
        let shared = engine.shared_core();

        let blue = argb(60, 120, 240, 255);
        let aa_fringe = argb(30, 60, 120, 255);
        let black = argb(0, 0, 0, 255);
        {
            let mut core = shared.lock().unwrap();
            core.prefs.magic_wand_tolerance = 12;
            let doc = core.active_doc_mut();
            let pixels = doc.layers[0].pixels_mut();
            pixels.fill(black);
            for y in 1..=6usize {
                for x in 1..=4usize {
                    pixels[y * 16 + x] = blue;
                }
                pixels[y * 16 + 5] = aa_fringe;
                pixels[y * 16 + 8] = aa_fringe;
                for x in 9..=12usize {
                    pixels[y * 16 + x] = blue;
                }
            }
            doc.mark_changed(true);
            // Simulate magic wand clicking left island at (2, 3)
            assert!(doc.apply_magic_wand(2, 3, 12, false, 32));
            let mask_before = doc.selection_mask.as_deref().unwrap();
            assert_eq!(mask_before[3 * 16 + 2], 255);
            assert_eq!(mask_before[3 * 16 + 10], 0);
        }

        // Click the new "Select Similar Color (with fringe)" button command
        engine.select_similar_color_with_fringe().unwrap();
        {
            let core = shared.lock().unwrap();
            let mask = core.active_doc().selection_mask.as_deref().unwrap();
            assert_eq!(mask[3 * 16 + 2], 255);
            assert_eq!(mask[3 * 16 + 10], 255);
            assert!(mask[3 * 16 + 5] > 100, "left fringe must be included");
            assert!(mask[3 * 16 + 8] > 100, "right fringe must be included");
            assert_eq!(mask[3 * 16 + 6], 0, "solid lineart must stay unselected");
        }

        // Undo reverts cleanly to single-island magic wand selection
        engine.undo().unwrap();
        {
            let core = shared.lock().unwrap();
            let mask = core.active_doc().selection_mask.as_deref().unwrap();
            assert_eq!(mask[3 * 16 + 2], 255);
            assert_eq!(mask[3 * 16 + 10], 0);
        }

        let _ = std::fs::remove_dir_all(dir);
    }
}
