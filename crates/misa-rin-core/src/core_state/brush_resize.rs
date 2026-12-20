use super::*;

// Include each tool's quick-size buttons and cover the rest of its supported range.
const PEN: &[f64] = &[
    1., 2., 5., 12., 24., 60., 120., 240., 500., 1000., 2000., 3500., 5000.,
];
const ERASER: &[f64] = &[
    1., 2., 4., 12., 24., 60., 120., 240., 500., 1000., 2000., 3500., 5000.,
];
const SPRAY: &[f64] = &[
    1., 2., 4., 8., 24., 60., 120., 240., 500., 1000., 2000., 3500., 5000.,
];
const ROUND_TOOL: &[f64] = &[1., 2., 4., 8., 12., 24., 60., 120., 240., 500.];

pub(super) struct BrushResize {
    tool: CanvasTool,
    device: u32,
    center: Point2,
    initial: f64,
}

impl CoreState {
    fn brush_size_options(tool: &CanvasTool) -> Option<(&'static [f64], f64, f64)> {
        match tool {
            CanvasTool::Pen
            | CanvasTool::PerspectivePen
            | CanvasTool::CurvePen
            | CanvasTool::VectorPen
            | CanvasTool::Shape => Some((PEN, 1., 5000.)),
            CanvasTool::Eraser => Some((ERASER, 1., 5000.)),
            CanvasTool::Spray => Some((SPRAY, 1., 5000.)),
            CanvasTool::Smudge | CanvasTool::Liquify => Some((ROUND_TOOL, 8., 500.)),
            CanvasTool::SelectionPen => Some((ROUND_TOOL, 1., 500.)),
            _ => None,
        }
    }

    pub(crate) fn tool_diameter(&self, tool: &CanvasTool) -> f64 {
        match tool {
            CanvasTool::Eraser => self.prefs.eraser_stroke_width,
            CanvasTool::Spray => self.prefs.spray_stroke_width,
            CanvasTool::Smudge => self.prefs.smudge_stroke_width,
            CanvasTool::Liquify => self.prefs.liquify_stroke_width,
            CanvasTool::SelectionPen => self.selection_pen_size,
            _ => self.prefs.pen_stroke_width,
        }
    }

    /// All diameter tracks use the same mapping for live input and the final commit.
    pub(crate) fn set_brush_size_pos(&mut self, tool: &CanvasTool, pos: f64) -> bool {
        let (min, max) = match tool {
            CanvasTool::Pen => self.prefs.pen_stroke_slider_range.bounds(),
            CanvasTool::Eraser => self.prefs.eraser_stroke_slider_range.bounds(),
            CanvasTool::Spray => self.prefs.spray_stroke_slider_range.bounds(),
            CanvasTool::Smudge | CanvasTool::Liquify => (8.0, 500.0),
            CanvasTool::SelectionPen => (1.0, 500.0),
            _ => return false,
        };
        self.set_tool_diameter(tool, log_pos_to_size(pos, min, max))
    }

    fn set_tool_diameter(&mut self, tool: &CanvasTool, size: f64) -> bool {
        let Some((_, min, max)) = Self::brush_size_options(tool) else {
            return false;
        };
        let field = match tool {
            CanvasTool::Eraser => &mut self.prefs.eraser_stroke_width,
            CanvasTool::Spray => &mut self.prefs.spray_stroke_width,
            CanvasTool::Smudge => &mut self.prefs.smudge_stroke_width,
            CanvasTool::Liquify => &mut self.prefs.liquify_stroke_width,
            CanvasTool::SelectionPen => &mut self.selection_pen_size,
            _ => &mut self.prefs.pen_stroke_width,
        };
        let size = round_stroke_width_clamped(size, min, max);
        if *field == size {
            return false;
        }
        *field = size;
        true
    }

    fn can_resize_brush(&self) -> bool {
        self.active_dialog == DialogKind::None
            && !self.text_tool.session_active
            && self.active_doc().free_transform.is_none()
            && !self.is_stroke_active()
    }

    pub(crate) fn step_brush_preset(&mut self, larger: bool) {
        let tool = self.active_tool.clone();
        let Some((presets, min, max)) = Self::brush_size_options(&tool) else {
            return;
        };
        if !self.can_resize_brush() || self.brush_resize.is_some() {
            return;
        }
        let current = self.tool_diameter(&tool);
        let next = if larger {
            presets
                .iter()
                .copied()
                .find(|size| *size > current && *size <= max)
        } else {
            presets
                .iter()
                .rev()
                .copied()
                .find(|size| *size < current && *size >= min)
        };
        if let Some(size) = next {
            self.set_tool_diameter(&tool, size);
            self.save_preferences_best_effort();
        }
    }

    /// Hidden cursors have no effect on the rendered overlay. A resize gesture
    /// draws its own indicator even when the regular brush cursor is hidden.
    pub(crate) fn visible_brush_diameter(&self) -> Option<f64> {
        if self.brush_resize.is_some() {
            return Some(self.brush_cursor().1);
        }
        if self.hover_active
            && Self::cursor_kind_id(
                &self.active_tool,
                self.active_doc().free_transform.is_some(),
            ) == "brush"
        {
            Some(self.tool_diameter(&self.active_tool))
        } else {
            None
        }
    }

    pub(crate) fn brush_cursor(&self) -> (Point2, f64, bool) {
        if let Some(drag) = &self.brush_resize {
            (drag.center, self.tool_diameter(&drag.tool), true)
        } else {
            (
                Point2::new(self.hover_x, self.hover_y),
                self.tool_diameter(&self.active_tool),
                false,
            )
        }
    }

    pub(super) fn handle_brush_resize(
        &mut self,
        kind: u32,
        pos: Point2,
        device: u32,
        mods: u32,
    ) -> Option<(bool, bool, bool)> {
        if kind == POINTER_DOWN && self.brush_resize.is_none() {
            if !pos.x.is_finite()
                || !pos.y.is_finite()
                || device == DEVICE_TOUCH
                || !self.shortcut_profile.matches_resize(mods)
                || !self.can_resize_brush()
            {
                return None;
            }
            let tool = if device == DEVICE_STYLUS_ERASER {
                CanvasTool::Eraser
            } else {
                self.active_tool.clone()
            };
            Self::brush_size_options(&tool)?;
            let initial = self.tool_diameter(&tool);
            let doc = self.active_doc();
            let (sin, cos) = doc.view_rotation_deg.to_radians().sin_cos();
            let right_x = if doc.mirror_preview { -cos } else { cos };
            // Start on the right edge of the existing brush in screen space.
            let center = Point2::new(pos.x - initial * 0.5 * right_x, pos.y + initial * 0.5 * sin);
            self.brush_resize = Some(BrushResize {
                device,
                tool,
                initial,
                center,
            });
        } else {
            let drag = self.brush_resize.as_ref()?;
            if (drag.device != device && kind != POINTER_CANCEL) || kind == POINTER_HOVER {
                return Some((false, false, false));
            }
            let tool = drag.tool.clone();
            let initial = drag.initial;
            let size = match kind {
                POINTER_MOVE | POINTER_UP if pos.x.is_finite() && pos.y.is_finite() => {
                    2.0 * (pos.x - drag.center.x).hypot(pos.y - drag.center.y)
                }
                POINTER_CANCEL => initial,
                POINTER_UP => self.tool_diameter(&tool),
                _ => return Some((false, false, false)),
            };
            let changed = self.set_tool_diameter(&tool, size);
            if kind == POINTER_MOVE && !changed {
                return Some((false, false, false));
            }
            if kind != POINTER_MOVE {
                self.brush_resize = None;
                if kind == POINTER_UP && self.tool_diameter(&tool) != initial {
                    self.save_preferences_best_effort();
                }
            }
        }
        self.active_doc_mut().mark_overlay_changed();
        if kind == POINTER_MOVE {
            crate::native_bridge::request_brush_size_frame();
            return Some((true, false, true));
        }
        self.bridge_mutated = true;
        Some((true, true, true))
    }
}
