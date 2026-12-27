//! A selection stroke uses the ordinary brush's rasterizer, wash tiles and
//! reversible preview. Only its alpha is combined with the pre-stroke mask.
use super::*;

pub(super) struct SelectionBrush {
    before: Option<Arc<Vec<u8>>>,
    erase: bool,
    pub(super) rows: Vec<Vec<u32>>,
    // A tablet taking over from mouse input or a hollow redraw can undo
    // earlier dabs. Only net differences should consume a history entry.
    changed_pixels: usize,
}

#[derive(Clone, Copy)]
pub(super) enum BrushSurface {
    Layer(usize),
    Selection,
}

impl BrushSurface {
    pub(super) fn layer(self, layers: &[LiveLayer]) -> Option<&LiveLayer> {
        match self {
            Self::Layer(i) => Some(&layers[i]),
            Self::Selection => None,
        }
    }

    pub(super) fn clip(self, mask: &Option<Arc<Vec<u8>>>) -> Option<&[u8]> {
        match self {
            Self::Layer(_) => mask.as_deref().map(Vec::as_slice),
            Self::Selection => None,
        }
    }

    pub(super) fn target<'a>(
        self,
        shared: &'a mut Option<SharedBrush>,
        layers: &'a mut [LiveLayer],
        selection: &'a mut Option<SelectionBrush>,
        preview: bool,
    ) -> BrushTarget<'a> {
        match self {
            Self::Layer(idx) => SharedBrush::target(shared, &mut layers[idx], preview),
            Self::Selection => BrushTarget::TransparentRows(&mut selection.as_mut().unwrap().rows),
        }
    }
}

impl LiveDocument {
    pub(crate) fn begin_selection_brush(&mut self, erase: bool, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            self.commit_tile_undo(history_limit);
        }
        if erase && self.selection_mask.is_none() {
            return false;
        }
        self.selection_brush = Some(SelectionBrush {
            before: self.selection_mask.clone(),
            erase,
            rows: vec![Vec::new(); self.height as usize],
            changed_pixels: 0,
        });
        // Selection sessions have no layer id. The recorder owns the same
        // temporary per-tile wash coverage as a layer stroke.
        self.tile_undo_recorder = Some(StrokeTileRecorder::new(
            String::new(),
            self.width,
            self.height,
            None,
            false,
            None,
        ));
        true
    }

    pub(crate) fn painting_selection(&self) -> bool {
        self.selection_brush.is_some()
    }

    pub(super) fn brush_surface(&self, layer_id: &str) -> Option<BrushSurface> {
        if layer_id.is_empty() && self.painting_selection() {
            Some(BrushSurface::Selection)
        } else {
            self.layer_index(layer_id).map(BrushSurface::Layer)
        }
    }

    pub(super) fn finish_selection_brush(&mut self, history_limit: Option<usize>) -> bool {
        let Some(brush) = self.selection_brush.take() else {
            return false;
        };
        self.tile_undo_recorder = None;
        let changed = brush.changed_pixels > 0;
        if let Some(limit) = history_limit
            && changed
        {
            if brush.erase {
                self.prune_empty_selection_mask();
            }
            self.push_selection_undo(brush.before, limit);
        } else {
            self.set_selection_mask_arc(brush.before);
            if changed {
                self.mark_selection_present_dirty((0, 0, self.width, self.height));
            }
        }
        changed
    }

    /// Always combine the *current whole stroke* against the same original
    /// coverage. Overlapping batches, preview pulls and hollow redraws must
    /// never apply a soft edge twice.
    pub(crate) fn sync_selection_brush(&mut self, rect: (i32, i32, i32, i32)) {
        let (x0, y0, x1, y1) = rect;
        let Some((x0, y0, x1, y1)) = clip_canvas_rect(self.width, self.height, x0, y0, x1, y1)
        else {
            return;
        };
        let brush = self.selection_brush.as_mut().unwrap();
        let width = self.width as usize;
        let mask = Arc::make_mut(
            self.selection_mask
                .get_or_insert_with(|| Arc::new(vec![0; width * self.height as usize])),
        );
        let mut changed = false;
        let previewing = self.brush_preview.is_some();
        for y in y0 as usize..y1 as usize {
            let row = &brush.rows[y];
            if row.is_empty() {
                continue;
            }
            let start = y * width + x0 as usize;
            let end = y * width + x1 as usize;
            let before = brush.before.as_ref().map(|m| &m[start..end]);
            for (i, (dest, pixel)) in mask[start..end]
                .iter_mut()
                .zip(&row[x0 as usize..x1 as usize])
                .enumerate()
            {
                let a = pixel >> 24;
                let base = before.map_or(0, |m| m[i]) as u32;
                let retained = div_255_round(base * (255 - a));
                let value = if brush.erase { retained } else { a + retained } as u8;
                if *dest != value {
                    if !previewing {
                        brush.changed_pixels += usize::from(value != base as u8);
                        brush.changed_pixels -= usize::from(*dest != base as u8);
                    }
                    *dest = value;
                    changed = true;
                }
            }
        }
        if let Some(preview) = self.brush_preview.as_mut() {
            preview.bounds = union_i32_rect(preview.bounds, Some(rect));
        } else if changed {
            self.invalidate_selection_cache();
            self.mark_overlay_changed();
        }
        self.mark_selection_present_dirty((x0 as u32, y0 as u32, x1 as u32, y1 as u32));
    }
}
