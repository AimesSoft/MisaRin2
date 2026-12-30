//! Selection Pen and Cross Fill preview coverage in the canvas surface. The document composite,
//! thumbnails, eyedropper, export and live references all stay untinted.
use super::{
    LiveDocument, SelectionContours, blend_normal_fast_argb, div_255_round, union_u32_bbox,
};
use crate::core_state::CoreState;
use misa_rin_protocol::misarin::{CanvasTool, ColorRangePreviewMode};
use std::sync::Arc;

type Rect = (u32, u32, u32, u32);
type DirtyFrame = (i32, u32, u32, u32, u32, u32, u32);

struct CanvasTint<'a> {
    mask: &'a [u8],
    argb: u32,
    clip: Option<&'a [u8]>,
    locked_pixels: Option<&'a [u32]>,
}

impl CoreState {
    pub(crate) fn visible_selection_polygons(&self) -> Vec<Vec<[u32; 2]>> {
        self.visible_selection_contours()
            .map_or_else(Vec::new, |c| c.polygons.clone())
    }

    pub(crate) fn visible_selection_contours(&self) -> Option<Arc<SelectionContours>> {
        let doc = self.active_doc();
        let contours = if let Some(cr) = doc.color_range.as_ref() {
            if cr.preview_mode != ColorRangePreviewMode::None {
                return None;
            }
            Arc::clone(&cr.preview_contours)
        } else if self.active_tool == CanvasTool::SelectionPen {
            return None;
        } else {
            doc.selection_contours()
        };
        (!contours.polygons.is_empty()).then_some(contours)
    }

    /// Commands and gestures can replace the whole mask (including undo) or
    /// switch tools. Direct pen dabs already report their own dirty rectangles.
    pub(crate) fn with_selection_display_update<R>(
        &mut self,
        update: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let before = self.selection_display_region();
        let result = update(self);
        let after = self.selection_display_region();
        if before != after
            && let Some(rect) = union_u32_bbox(before.map(|(_, r)| r), after.map(|(_, r)| r))
        {
            self.active_doc_mut().mark_selection_present_dirty(rect);
        }
        result
    }

    fn selection_display_region(&self) -> Option<(*const u8, Rect)> {
        if self.active_tool == CanvasTool::EncloseFill {
            let (tint, rect) = self.active_doc().cross_tint()?;
            return Some((tint.mask.as_ptr(), rect));
        }
        if self.active_tool != CanvasTool::SelectionPen {
            return None;
        }
        let doc = self.active_doc();
        let mask = doc.selection_mask.as_ref()?;
        // Never force an uncached full-mask bounds scan during a stroke.
        let rect = if doc.active_stroke.is_some() {
            (0, 0, doc.width, doc.height)
        } else {
            let s = doc.selection_state();
            if !s.has_selection {
                return None;
            }
            (
                s.bounds_x as u32,
                s.bounds_y as u32,
                (s.bounds_x + s.bounds_w) as u32,
                (s.bounds_y + s.bounds_h) as u32,
            )
        };
        Some((mask.as_ptr(), rect))
    }

    /// The preview closure can temporarily revise pending pen dabs. Read the
    /// mask inside it, after the document pixels and their proof have been copied.
    pub(crate) fn write_canvas_rgba(&mut self, output: &mut [u8]) -> usize {
        let tool = self.active_tool.clone();
        self.with_canvas_preview(|doc| {
            let n = doc.write_composite_rgba_into(output, true);
            doc.tint_selection::<false>(&mut output[..n], 0, 0, doc.width, &tool);
            n
        })
    }

    /// Pull native premultiplied BGRA, including the live streamline tail.
    pub fn write_canvas_dirty_bgra(
        &mut self,
        mut output: Option<&mut [u8]>,
        force_full: bool,
    ) -> DirtyFrame {
        let tool = self.active_tool.clone();
        self.with_canvas_preview(|doc| {
            let frame = doc.write_dirty_bgra_premul_into(output.as_deref_mut(), force_full);
            if let Some(dst) = output {
                doc.tint_dirty_frame::<true>(dst, frame, &tool);
            }
            frame
        })
    }

    /// All regions see one provisional tail and use consecutive packed rows.
    /// Return (status, width, height, number of rectangles).
    pub(crate) fn write_canvas_regions(
        &mut self,
        mut output: Option<&mut [u8]>,
        rects: &mut [[u32; 4]],
    ) -> (i32, u32, u32, usize) {
        if rects.is_empty() {
            return (0, 0, 0, 0);
        }
        let tool = self.active_tool.clone();
        self.with_canvas_preview(|doc| {
            if let Some(n) = doc.try_pack_bgra(output.as_deref_mut(), rects) {
                if n <= 0 {
                    return (n, doc.width, doc.height, 0);
                }
                let mut dst = output.unwrap();
                for &[x, y, w, h] in &rects[..n as usize] {
                    let (region, rest) = dst.split_at_mut(w as usize * h as usize * 4);
                    doc.tint_selection::<true>(region, x, y, w, &tool);
                    dst = rest;
                }
                return (1, doc.width, doc.height, n as usize);
            }
            let frame = doc.write_dirty_bgra_premul_into(output.as_deref_mut(), false);
            let (status, w, h, x, y, rw, rh) = frame;
            if let Some(dst) = output {
                doc.tint_dirty_frame::<true>(dst, frame, &tool);
            }
            if status > 0 {
                rects[0] = [x, y, rw, rh];
            }
            (status, w, h, usize::from(status > 0))
        })
    }

    #[cfg(any(test, target_family = "wasm"))]
    pub(crate) fn write_canvas_dirty_rgba(
        &mut self,
        output: &mut Vec<u8>,
        force_full: bool,
    ) -> DirtyFrame {
        let tool = self.active_tool.clone();
        self.with_canvas_preview(|doc| {
            let mut frame = doc.write_dirty_rgba_into(Some(output), force_full);
            if frame.0 < 0 {
                output.resize((-frame.0) as usize, 0);
                frame = doc.write_dirty_rgba_into(Some(output), force_full);
            }
            doc.tint_dirty_frame::<false>(output, frame, &tool);
            frame
        })
    }
}

impl LiveDocument {
    pub(crate) fn mark_selection_present_dirty(&mut self, rect: Rect) {
        self.updates.present.add(rect);
        self.present_dirty_rect = union_u32_bbox(self.present_dirty_rect, Some(rect));
        if !self.in_brush_preview() {
            crate::native_bridge::bump_present_revision();
        }
    }

    fn cross_tint(&self) -> Option<(CanvasTint<'_>, Rect)> {
        let session = self.active_stroke.as_ref()?;
        let fill = session.cross_fill.as_deref()?;
        let bounds = fill.bounds()?;
        let idx = self.selected_layer_index()?;
        let layer = &self.layers[idx];
        if layer.id != session.layer_id || !self.is_effective_visible(idx) || layer.opacity <= 0.0 {
            return None;
        }
        let color = session.stroke_color_argb;
        let alpha = div_255_round((color >> 24) * 153); // 60% of the selected opacity.
        Some((
            CanvasTint {
                mask: fill.mask(),
                argb: (alpha << 24) | (color & 0x00ff_ffff),
                clip: self.selection_mask.as_ref().map(|m| m.as_slice()),
                locked_pixels: layer.alpha_lock.then_some(layer.pixels.as_slice()),
            },
            bounds,
        ))
    }

    fn tint_dirty_frame<const BGRA: bool>(
        &self,
        output: &mut [u8],
        frame: DirtyFrame,
        tool: &CanvasTool,
    ) {
        let (status, _, _, x, y, w, h) = frame;
        if status > 0 {
            let len = w as usize * h as usize * 4;
            self.tint_selection::<BGRA>(&mut output[..len], x, y, w, tool);
        }
    }

    fn tint_selection<const BGRA: bool>(
        &self,
        output: &mut [u8],
        x: u32,
        y: u32,
        w: u32,
        tool: &CanvasTool,
    ) {
        if self.color_range.is_some() {
            return self.render_color_range_preview::<BGRA>(output, x, y, w);
        }
        let tint = match tool {
            CanvasTool::SelectionPen => {
                let Some(mask) = self.selection_mask.as_deref() else {
                    return;
                };
                let alpha = (CoreState::selection_fill_alpha(tool) * 255.0).round() as u32;
                CanvasTint {
                    mask,
                    argb: (alpha << 24) | 0x008A_2BE2,
                    clip: None,
                    locked_pixels: None,
                }
            }
            CanvasTool::EncloseFill => {
                let Some((tint, _)) = self.cross_tint() else {
                    return;
                };
                tint
            }
            _ => return,
        };
        let len = self.width as usize * self.height as usize;
        if w == 0
            || tint.mask.len() != len
            || tint.clip.is_some_and(|m| m.len() != len)
            || tint.locked_pixels.is_some_and(|p| p.len() != len)
        {
            return;
        }
        let [alpha, r, g, b] = tint.argb.to_be_bytes().map(u32::from);
        let rgb = if BGRA { [b, g, r] } else { [r, g, b] };
        let stride = self.width as usize;
        let mirror = self.mirror_preview;
        let start = if mirror { self.width - x - w } else { x } as usize;
        let row_width = w as usize;
        for (row, dst) in output.chunks_exact_mut(row_width * 4).enumerate() {
            let first = (y as usize + row) * stride + start;
            let coverage = &tint.mask[first..first + row_width];
            for (col, px) in dst.chunks_exact_mut(4).enumerate() {
                let src = if mirror { row_width - 1 - col } else { col };
                let mut a = div_255_round(coverage[src] as u32 * alpha);
                if a == 0 {
                    continue;
                }
                if let Some(clip) = tint.clip {
                    a = div_255_round(a * clip[first + src] as u32);
                    if a == 0 {
                        continue;
                    }
                }
                if let Some(locked) = tint.locked_pixels {
                    // Keep the composited alpha intact. A translucent locked layer
                    // contributes only its share of the visible colour.
                    let da = px[3] as u32;
                    let la = (locked[first + src] >> 24).min(da);
                    if la == 0 {
                        continue;
                    }
                    a = (a * la + da / 2) / da;
                    for (c, color) in px.iter_mut().zip(rgb) {
                        let color = if BGRA {
                            div_255_round(color * da)
                        } else {
                            color
                        };
                        *c = div_255_round(color * a + *c as u32 * (255 - a)) as u8;
                    }
                } else if BGRA {
                    for (c, color) in px.iter_mut().zip([b, g, r, 255]) {
                        *c = div_255_round(color * a + *c as u32 * (255 - a)) as u8;
                    }
                } else {
                    let dst = u32::from_be_bytes([px[3], px[0], px[1], px[2]]);
                    let out = blend_normal_fast_argb(dst, (a << 24) | (tint.argb & 0x00ff_ffff));
                    px.copy_from_slice(&out.rotate_left(8).to_be_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MisaRinEngine;
    use crate::native_bridge::premultiply_android_canvas;
    use misa_rin_protocol::misarin::{CanvasCommands, WorkspaceCommands};

    #[test]
    fn cross_preview_honours_clip_mirror_and_alpha_lock_without_painting() {
        use crate::core_state::{DEVICE_MOUSE, POINTER_DOWN};
        use misa_rin_formats::preferences::EncloseMode;

        let dir = std::env::temp_dir().join(format!("misarin-cross-tint-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine
            .new_canvas_with_options("cross".into(), 16, 16, 0)
            .unwrap();
        engine.select_tool(CanvasTool::EncloseFill).unwrap();
        let shared = engine.shared_core();
        let mut full = [0; 16 * 16 * 4];
        let offset = (16 + 12) * 4;
        {
            let mut core = shared.lock().unwrap();
            core.prefs.primary_color = 0xff14_32c8;
            core.prefs.enclose.mode = EncloseMode::Cross;
            core.prefs.enclose.ignore_exterior = false;
            core.prefs.enclose.gap = 0;
            let mut mask = vec![0; 16 * 16];
            mask[17..19].copy_from_slice(&[255, 128]);
            core.active_doc_mut().set_selection_mask_owned(Some(mask));
            core.handle_pointer_event(POINTER_DOWN, 1., 1., 1., 0., 0., DEVICE_MOUSE, 0, 1000.);
            core.active_doc_mut().mirror_preview = true;
            assert_eq!(core.write_canvas_dirty_bgra(Some(&mut full), true).0, 2);
            assert_eq!(
                &full[offset..offset + 12],
                &[0, 0, 0, 0, 60, 15, 6, 77, 120, 30, 12, 153]
            );
            core.active_doc_mut()
                .mark_selection_present_dirty((1, 1, 4, 2));
            let mut rgba = Vec::new();
            assert_eq!(
                core.write_canvas_dirty_rgba(&mut rgba, false),
                (1, 16, 16, 12, 1, 3, 1)
            );
            assert_eq!(rgba, [0, 0, 0, 0, 20, 50, 200, 77, 20, 50, 200, 153]);
            assert_eq!(core.active_doc().selected_layer().unwrap().pixels[17], 0);
            core.active_doc_mut()
                .selected_layer_mut()
                .unwrap()
                .alpha_lock = true;
            core.write_canvas_rgba(&mut full);
            assert_eq!(full, [0; 16 * 16 * 4]);
            core.active_doc_mut()
                .selected_layer_mut()
                .unwrap()
                .alpha_lock = false;
            core.write_canvas_rgba(&mut full);
            assert_eq!(&full[offset..offset + 12], &rgba);
        }
        engine.select_tool(CanvasTool::Pen).unwrap();
        let mut core = shared.lock().unwrap();
        assert!(core.write_canvas_dirty_bgra(Some(&mut full), false).0 > 0);
        assert_eq!(full, [0; 16 * 16 * 4]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selection_display_matches_coverage_in_mirrored_patches_and_full_frames() {
        let dir =
            std::env::temp_dir().join(format!("misarin-selection-tint-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine
            .new_canvas_with_options("tint".into(), 16, 16, 0)
            .unwrap();
        engine.select_tool(CanvasTool::SelectionPen).unwrap();
        let shared = engine.shared_core();
        let mut full = [0; 16 * 16 * 4];
        let mut rgba = Vec::new();
        {
            let mut core = shared.lock().unwrap();
            let doc = core.active_doc_mut();
            doc.mirror_preview = true;
            let mut mask = vec![0; 16 * 16];
            mask[17..20].copy_from_slice(&[255, 128, 64]);
            doc.set_selection_mask_owned(Some(mask));
            assert_eq!(core.write_canvas_dirty_bgra(Some(&mut full), false).0, 2);
            let expected = [12, 2, 7, 13, 23, 4, 14, 26, 45, 9, 28, 51];
            let offset = (16 + 12) * 4;
            assert_eq!(&full[offset..offset + 12], &expected);
            core.active_doc_mut()
                .mark_selection_present_dirty((1, 1, 4, 2));
            let mut patch = [0; 12];
            assert_eq!(core.write_canvas_dirty_bgra(None, false).0, -12);
            assert_eq!(
                core.write_canvas_dirty_bgra(Some(&mut patch), false),
                (1, 16, 16, 12, 1, 3, 1)
            );
            assert_eq!(patch, expected);
            core.active_doc_mut()
                .mark_selection_present_dirty((1, 1, 4, 2));
            assert_eq!(
                core.write_canvas_dirty_rgba(&mut rgba, false),
                (1, 16, 16, 12, 1, 3, 1)
            );
            assert_eq!(rgba, [138, 43, 226, 13, 138, 43, 226, 26, 138, 43, 226, 51]);
            assert!(
                core.active_doc_mut()
                    .ensure_composite_rgba(true)
                    .iter()
                    .all(|&v| v == 0)
            );
            assert_eq!(core.active_doc().sample_eyedropper_argb(1, 1, false), 0);
            assert_eq!(core.write_canvas_rgba(&mut full), full.len());
            assert_eq!(&full[offset..offset + 12], &rgba);
        }
        premultiply_android_canvas(&mut rgba);
        assert_eq!(rgba, [7, 2, 12, 13, 14, 4, 23, 26, 28, 9, 45, 51]);

        // A tool switch or undo must repaint the old and new mask, even when
        // no underlying layer pixels changed since the last incremental pull.
        let pull = || {
            let mut core = shared.lock().unwrap();
            let mut patch = [0; 12];
            assert_eq!(
                core.write_canvas_dirty_bgra(Some(&mut patch), false),
                (1, 16, 16, 12, 1, 3, 1)
            );
            patch
        };
        engine.select_tool(CanvasTool::Pen).unwrap();
        assert_eq!(pull(), [0; 12]);
        engine.select_tool(CanvasTool::SelectionPen).unwrap();
        let tinted = pull();
        assert_ne!(tinted, [0; 12]);
        engine.deselect().unwrap();
        assert_eq!(pull(), [0; 12]);
        engine.undo().unwrap();
        assert_eq!(pull(), tinted);
        engine.redo().unwrap();
        assert_eq!(pull(), [0; 12]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
