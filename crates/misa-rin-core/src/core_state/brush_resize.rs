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
            CanvasTool::Eraser | CanvasTool::IntersectEraser => Some((ERASER, 1., 5000.)),
            CanvasTool::Spray | CanvasTool::Scatter => Some((SPRAY, 1., 5000.)),
            CanvasTool::Smudge | CanvasTool::Grab | CanvasTool::Liquify => {
                Some((ROUND_TOOL, 8., 500.))
            }
            CanvasTool::SelectionPen => Some((ROUND_TOOL, 1., 500.)),
            _ => None,
        }
    }

    pub(crate) fn tool_diameter(&self, tool: &CanvasTool) -> f64 {
        match tool {
            CanvasTool::Eraser | CanvasTool::IntersectEraser => self.prefs.eraser_stroke_width,
            CanvasTool::Spray => self.prefs.spray_stroke_width,
            CanvasTool::Scatter => self.prefs.scatter_stroke_width,
            CanvasTool::Smudge => self.prefs.smudge_stroke_width,
            CanvasTool::Grab => self.prefs.grab_stroke_width,
            CanvasTool::Liquify => self.prefs.liquify_stroke_width,
            CanvasTool::SelectionPen => self.selection_pen_size,
            _ => self.prefs.pen_stroke_width,
        }
    }

    /// All diameter tracks use the same mapping for live input and the final commit.
    pub(crate) fn set_brush_size_pos(&mut self, tool: &CanvasTool, pos: f64) -> bool {
        let (min, max) = match tool {
            CanvasTool::Pen => self.prefs.pen_stroke_slider_range.bounds(),
            CanvasTool::Eraser | CanvasTool::IntersectEraser => {
                self.prefs.eraser_stroke_slider_range.bounds()
            }
            CanvasTool::Spray => self.prefs.spray_stroke_slider_range.bounds(),
            CanvasTool::Scatter => self.prefs.scatter_stroke_slider_range.bounds(),
            CanvasTool::Smudge | CanvasTool::Grab | CanvasTool::Liquify => (8.0, 500.0),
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
            CanvasTool::Eraser | CanvasTool::IntersectEraser => &mut self.prefs.eraser_stroke_width,
            CanvasTool::Spray => &mut self.prefs.spray_stroke_width,
            CanvasTool::Scatter => &mut self.prefs.scatter_stroke_width,
            CanvasTool::Smudge => &mut self.prefs.smudge_stroke_width,
            CanvasTool::Grab => &mut self.prefs.grab_stroke_width,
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

    /// Effective diameter of the freehand stroke currently being painted. The
    /// active session stores the radius of the last rendered dab, which already
    /// includes pressure dynamics and stabilizer smoothing, so the ring matches
    /// the ink under the pen. Dummy sessions used by non-paint tools and
    /// stroke-less transforms are ignored.
    fn active_stroke_cursor_diameter(&self) -> Option<f64> {
        let session = self.active_doc().active_stroke.as_ref()?;
        if !session.is_freehand_paint {
            return None;
        }
        let base = session.base_radius * 2.0;
        if !base.is_finite() || base <= 0.0 {
            return None;
        }
        // Virtual pressure starts at zero and can lag behind the pointer
        // while the lift window is pending. It shapes the ink, not the ring.
        if !self.prefs.brush_cursor_follows_pressure
            || matches!(session.pressure_source, PressureSource::Virtual(_))
        {
            return Some(base);
        }
        let diameter = session.last_radius as f64 * 2.0;
        if diameter.is_finite() && diameter > 0.0 {
            Some(diameter.clamp(0.04, 8192.0))
        } else {
            Some(base)
        }
    }

    /// Live pressure-tracked brush cursor diameter pushed over the lock-free
    /// zero-allocation native bridge channel while a freehand stroke is active.
    /// Returns `None` outside an active stroke, when pressure-following is
    /// disabled, or during an Alt-drag resize so hosts fall back to the static
    /// `overlay.cursor.diameter`.
    pub(crate) fn live_brush_cursor_diameter(&self) -> Option<f64> {
        if self.brush_resize.is_some() || !self.prefs.brush_cursor_follows_pressure {
            return None;
        }
        self.active_stroke_cursor_diameter()
    }

    /// Static brush cursor state serialized into `overlay.cursor`. Never carries
    /// transient mid-stroke pressure diameters so `overlay_json` stays clean and
    /// unpolluted even if an unrelated overlay update occurs mid-stroke.
    pub(crate) fn static_brush_cursor(&self) -> (Point2, f64, bool) {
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

    /// Hidden cursors have no effect on the rendered overlay. A resize gesture
    /// draws its own indicator even when the regular brush cursor is hidden.
    pub(crate) fn visible_brush_diameter(&self) -> Option<f64> {
        if self.brush_resize.is_some() {
            return Some(self.static_brush_cursor().1);
        }
        if self.hover_active
            && Self::cursor_kind_id(
                &self.active_tool,
                self.active_doc().free_transform.is_some(),
            ) == "brush"
        {
            Some(self.static_brush_cursor().1)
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
                self.active_stroke_cursor_diameter()
                    .unwrap_or_else(|| self.tool_diameter(&self.active_tool)),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_HOVER, POINTER_MOVE, POINTER_UP};
    use misa_rin_protocol::misarin::CanvasTool;

    fn with_brush(test: impl FnOnce(&mut CoreState)) {
        let dir = std::env::temp_dir().join(format!(
            "misarin-cursor-pressure-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut core = CoreState::initialize(Some(dir.clone()));
        core.brush_library.select_preset("pen");
        core.active_tool = CanvasTool::Pen;
        core.prefs.pen_stroke_width = 32.0;
        core.prefs.eraser_stroke_width = 32.0;
        core.prefs.primary_color = 0xff00_0000;
        core.prefs.stylus_pressure_enabled = true;
        core.prefs.streamline_strength = 0.0;
        core.prefs.stroke_stabilizer_strength = 0.0;
        core.prefs.brush_cursor_follows_pressure = true;
        let mut doc = crate::document::LiveDocument::new("cursor", 256, 112, 0xffff_ffff);
        doc.view_zoom = 1.0;
        core.documents = vec![doc];
        core.active_doc_index = 0;
        test(&mut core);
        drop(core);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn overlay_diameter(core: &CoreState) -> f64 {
        let overlay: serde_json::Value = serde_json::from_str(&core.build_overlay_json()).unwrap();
        overlay["cursor"]["diameter"].as_f64().unwrap()
    }

    #[test]
    fn brush_cursor_follows_active_stroke_pressure_and_returns_to_base() {
        with_brush(|core| {
            let base = core.tool_diameter(&CanvasTool::Pen);
            assert_eq!(base, 32.0);

            // Hovering without contact always shows the configured base size.
            core.handle_pointer_event(
                POINTER_HOVER,
                40.0,
                50.0,
                0.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                1.0,
            );
            assert_eq!(core.brush_cursor().1, base);
            assert_eq!(core.visible_brush_diameter(), Some(base));

            core.handle_pointer_event(
                POINTER_DOWN,
                40.0,
                50.0,
                0.25,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                10.0,
            );
            for (x, pressure, ms) in [
                (55.0, 0.2, 20.0),
                (70.0, 0.2, 30.0),
                (85.0, 0.2, 40.0),
                (100.0, 1.0, 50.0),
                (115.0, 1.0, 60.0),
            ] {
                core.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    50.0,
                    pressure,
                    0.0,
                    0.0,
                    DEVICE_STYLUS,
                    0,
                    ms,
                );
                let session = core
                    .active_doc()
                    .active_stroke
                    .as_ref()
                    .expect("active stroke session");
                assert!(session.is_freehand_paint);
                let expected = (session.last_radius as f64 * 2.0).clamp(0.04, 8192.0);
                let diameter = core.brush_cursor().1;
                assert!(
                    (diameter - expected).abs() < 1e-6,
                    "cursor {diameter} should match active dab diameter {expected}"
                );
                assert_eq!(core.live_brush_cursor_diameter(), Some(diameter));
                // Static overlay JSON stays at the base diameter while live pressure travels over the atomic bridge.
                assert!((overlay_diameter(core) - base).abs() < 1e-9);
                assert_eq!(core.visible_brush_diameter(), Some(base));
                if pressure < 1.0 {
                    assert!(diameter < base, "light pressure should shrink the ring");
                }
            }
            let light_pressure = core.brush_cursor().1;

            // Opting out keeps the ring at the fixed maximum diameter mid-stroke and disables the live override.
            core.prefs.brush_cursor_follows_pressure = false;
            assert_eq!(core.brush_cursor().1, base);
            assert_eq!(core.live_brush_cursor_diameter(), None);
            assert!((overlay_diameter(core) - base).abs() < 1e-9);
            core.prefs.brush_cursor_follows_pressure = true;
            assert!(core.brush_cursor().1 < base);
            assert_eq!(
                core.live_brush_cursor_diameter(),
                Some(core.brush_cursor().1)
            );

            // Dynamic radii exceeding the base size are reported faithfully without clamping down to `base`.
            core.active_doc_mut()
                .active_stroke
                .as_mut()
                .unwrap()
                .last_radius = 24.0;
            assert!((core.brush_cursor().1 - 48.0).abs() < 1e-6);
            assert_eq!(core.live_brush_cursor_diameter(), Some(48.0));

            core.handle_pointer_event(
                POINTER_UP,
                115.0,
                50.0,
                1.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                70.0,
            );
            assert!(core.active_doc().active_stroke.is_none());
            assert_eq!(core.brush_cursor().1, base);
            assert_eq!(core.live_brush_cursor_diameter(), None);
            assert_eq!(core.visible_brush_diameter(), Some(base));
            assert_ne!(light_pressure, base);
        });
    }

    #[test]
    fn spray_and_selection_pen_cursors_track_their_effective_pressure_radius() {
        with_brush(|core| {
            // Spray (soft airbrush mode) tracks the pressure-scaled particle radius.
            core.active_tool = CanvasTool::Spray;
            core.prefs.spray_mode = misa_rin_formats::preferences::SprayMode::Smudge;
            core.prefs.spray_stroke_width = 40.0;
            core.handle_pointer_event(
                POINTER_HOVER,
                50.0,
                50.0,
                0.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                1.0,
            );
            assert_eq!(core.brush_cursor().1, 40.0);
            core.handle_pointer_event(
                POINTER_DOWN,
                50.0,
                50.0,
                0.5,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                10.0,
            );
            core.handle_pointer_event(
                POINTER_MOVE,
                70.0,
                50.0,
                0.2,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                20.0,
            );
            let session = core.active_doc().active_stroke.as_ref().unwrap();
            let expected = (session.last_radius as f64 * 2.0).clamp(0.04, 8192.0);
            let diameter = core.brush_cursor().1;
            assert!((diameter - expected).abs() < 1e-6);
            assert_eq!(core.live_brush_cursor_diameter(), Some(diameter));
            assert!(diameter < 40.0);
            core.handle_pointer_event(
                POINTER_UP,
                70.0,
                50.0,
                0.2,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                30.0,
            );
            assert_eq!(core.brush_cursor().1, 40.0);

            // Selection pen has no layer id but is a pressure-following brush cursor.
            core.active_tool = CanvasTool::SelectionPen;
            core.selection_pen_size = 20.0;
            core.prefs.selection_pen_pressure_enabled = true;
            core.handle_pointer_event(
                POINTER_HOVER,
                60.0,
                60.0,
                0.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                40.0,
            );
            assert_eq!(core.brush_cursor().1, 20.0);
            core.handle_pointer_event(
                POINTER_DOWN,
                60.0,
                60.0,
                0.5,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                50.0,
            );
            core.handle_pointer_event(
                POINTER_MOVE,
                80.0,
                60.0,
                0.2,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                60.0,
            );
            let session = core.active_doc().active_stroke.as_ref().unwrap();
            assert!(session.is_freehand_paint);
            let expected = (session.last_radius as f64 * 2.0).clamp(0.04, 8192.0);
            let diameter = core.brush_cursor().1;
            assert!((diameter - expected).abs() < 1e-6);
            assert_eq!(core.live_brush_cursor_diameter(), Some(diameter));
            assert!(diameter < 20.0);
            core.handle_pointer_event(
                POINTER_UP,
                80.0,
                60.0,
                0.2,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                70.0,
            );
            assert_eq!(core.brush_cursor().1, 20.0);
        });
    }
}
