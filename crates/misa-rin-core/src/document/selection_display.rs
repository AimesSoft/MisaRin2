//! Selection Pen previews coverage in the canvas surface. The document composite,
//! thumbnails, eyedropper, export and live references all stay untinted.
use super::{
    LiveDocument, SelectionContours, blend_normal_fast_argb, div_255_round, union_u32_bbox,
};
use crate::core_state::CoreState;
use misa_rin_protocol::misarin::{CanvasTool, ColorRangePreviewMode};
use std::sync::Arc;

type Rect = (u32, u32, u32, u32);
type DirtyFrame = (i32, u32, u32, u32, u32, u32, u32);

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

    fn selection_display_region(&self) -> Option<(*const Vec<u8>, Rect)> {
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
        Some((Arc::as_ptr(mask), rect))
    }

    /// The preview closure can temporarily revise pending pen dabs. Read the
    /// mask inside it, after the document pixels and their proof have been copied.
    pub(crate) fn write_canvas_rgba(&mut self, output: &mut [u8]) -> usize {
        let tint = self.active_tool == CanvasTool::SelectionPen;
        self.with_canvas_preview(|doc| {
            let n = doc.write_composite_rgba_into(output, true);
            if doc.color_range.is_some() {
                doc.render_color_range_preview::<false>(&mut output[..n], 0, 0, doc.width);
            } else if tint {
                doc.tint_selection::<false>(&mut output[..n], 0, 0, doc.width);
            }
            n
        })
    }

    /// Pull native premultiplied BGRA, including the live streamline tail.
    pub fn write_canvas_dirty_bgra(
        &mut self,
        mut output: Option<&mut [u8]>,
        force_full: bool,
    ) -> DirtyFrame {
        let tint = self.active_tool == CanvasTool::SelectionPen;
        self.with_canvas_preview(|doc| {
            let frame = doc.write_dirty_bgra_premul_into(output.as_deref_mut(), force_full);
            if let Some(dst) = output {
                if doc.color_range.is_some() {
                    doc.render_color_range_dirty_frame::<true>(dst, frame);
                } else if tint {
                    doc.tint_dirty_frame::<true>(dst, frame);
                }
            }
            frame
        })
    }

    #[cfg(any(test, target_family = "wasm"))]
    pub(crate) fn write_canvas_dirty_rgba(
        &mut self,
        output: &mut Vec<u8>,
        force_full: bool,
    ) -> DirtyFrame {
        let tint = self.active_tool == CanvasTool::SelectionPen;
        self.with_canvas_preview(|doc| {
            let mut frame = doc.write_dirty_rgba_into(Some(output), force_full);
            if frame.0 < 0 {
                output.resize((-frame.0) as usize, 0);
                frame = doc.write_dirty_rgba_into(Some(output), force_full);
            }
            if doc.color_range.is_some() {
                doc.render_color_range_dirty_frame::<false>(output, frame);
            } else if tint {
                doc.tint_dirty_frame::<false>(output, frame);
            }
            frame
        })
    }
}

impl LiveDocument {
    pub(crate) fn mark_selection_present_dirty(&mut self, rect: Rect) {
        self.present_dirty_rect = union_u32_bbox(self.present_dirty_rect, Some(rect));
        if !self.in_brush_preview() {
            crate::native_bridge::bump_present_revision();
        }
    }

    fn tint_dirty_frame<const BGRA: bool>(&self, output: &mut [u8], frame: DirtyFrame) {
        let (status, _, _, x, y, w, h) = frame;
        if status > 0 {
            let len = w as usize * h as usize * 4;
            self.tint_selection::<BGRA>(&mut output[..len], x, y, w);
        }
    }

    fn render_color_range_dirty_frame<const BGRA: bool>(
        &self,
        output: &mut [u8],
        frame: DirtyFrame,
    ) {
        let (status, _, _, x, y, w, h) = frame;
        if status > 0 {
            let len = w as usize * h as usize * 4;
            self.render_color_range_preview::<BGRA>(&mut output[..len], x, y, w);
        }
    }

    fn tint_selection<const BGRA: bool>(&self, output: &mut [u8], x: u32, y: u32, w: u32) {
        let Some(mask) = self.selection_mask.as_deref() else {
            return;
        };
        if w == 0 || mask.len() != self.width as usize * self.height as usize {
            return;
        }
        let alpha =
            (CoreState::selection_fill_alpha(&CanvasTool::SelectionPen) * 255.0).round() as u32;
        let stride = self.width as usize;
        let mirror = self.mirror_preview;
        let start = if mirror { self.width - x - w } else { x } as usize;
        let row_width = w as usize;
        for (row, dst) in output.chunks_exact_mut(row_width * 4).enumerate() {
            let first = (y as usize + row) * stride + start;
            let coverage = &mask[first..first + row_width];
            for (col, px) in dst.chunks_exact_mut(4).enumerate() {
                let src = if mirror { row_width - 1 - col } else { col };
                let a = div_255_round(coverage[src] as u32 * alpha);
                if a == 0 {
                    continue;
                }
                if BGRA {
                    for (c, color) in px.iter_mut().zip([226, 43, 138, 255]) {
                        *c = div_255_round(color * a + *c as u32 * (255 - a)) as u8;
                    }
                } else {
                    let dst = u32::from_be_bytes([px[3], px[0], px[1], px[2]]);
                    let out = blend_normal_fast_argb(dst, (a << 24) | 0x008A_2BE2);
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
    use misa_rin_protocol::misarin::Commands;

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
