//! Photoshop-compatible cubic Bézier Pen Tool (`CanvasTool::VectorPen`) state & geometry.
//!
//! Supported Photoshop interactions:
//! - Click to place corner anchor points; click-and-drag to pull symmetric smooth Bézier handles.
//! - Hold `Shift` while placing anchors or pulling handles to constrain angle to 45° increments.
//! - Hold `Space` while dragging a newly placed anchor to reposition it in place (handles move with it).
//! - Hold `Alt/Option` while dragging a newly placed anchor handle to break symmetry and adjust only the outgoing handle.
//! - Click the start anchor (`index == 0`, with `>= 2` anchors) to close the path; drag on the start anchor to pull its closing handles.
//! - Hover on any path segment (with `auto_add_delete`) and click to insert an anchor via exact de Casteljau splitting (zero curve drift).
//! - Click any existing interior anchor (with `auto_add_delete`) to remove it (clicking any anchor on a closed path deletes it).
//! - Hold `Alt/Option` (Convert Point Tool):
//!   - Click the last anchor of an open path to retract/break its outgoing handle (classic PS corner-out).
//!   - Click an existing smooth anchor without dragging to convert it to a corner anchor (retract both handles).
//!   - Drag an existing anchor to pull fresh symmetric smooth handles.
//!   - Drag any visible handle endpoint to break symmetry and adjust that side independently.
//! - Hold `Cmd` (macOS) / `Ctrl` (Windows/Linux) (Direct Selection Tool):
//!   - Click/drag any anchor to select and move it together with its handles.
//!   - Click/drag any visible handle endpoint to adjust curve tension (keeps symmetry unless already broken).
//! - Live rubber-band preview of the upcoming cubic segment from the active end anchor to the cursor.

use misa_rin_creative::Point2;
use serde_json::{Value, json};

use crate::core_state::{MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT, MOD_SPACE};

/// Screen-space hit thresholds (divided by `view_zoom` into canvas pixels).
const ANCHOR_HIT_PX: f64 = 9.0;
const HANDLE_HIT_PX: f64 = 8.0;
const SEGMENT_HIT_PX: f64 = 7.0;
const DRAG_ACTIVATION_PX: f64 = 2.5;

#[derive(Clone, Debug, PartialEq)]
pub struct VectorPenAnchor {
    pub pos: Point2,
    /// Incoming cubic control handle in absolute canvas coordinates.
    pub handle_in: Option<Point2>,
    /// Outgoing cubic control handle in absolute canvas coordinates.
    pub handle_out: Option<Point2>,
    /// True once symmetry between `handle_in` and `handle_out` has been broken via `Alt`.
    pub broken: bool,
}

impl VectorPenAnchor {
    pub fn corner(pos: Point2) -> Self {
        Self {
            pos,
            handle_in: None,
            handle_out: None,
            broken: false,
        }
    }

    #[inline]
    pub fn has_handles(&self) -> bool {
        self.handle_in.is_some() || self.handle_out.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum VectorPenHoverKind {
    None,
    CloseStart,
    AddAnchor {
        segment: usize,
        t: f64,
        point: Point2,
    },
    DeleteAnchor(usize),
    ConvertAnchor(usize),
    SelectAnchor(usize),
    SelectHandle(usize, bool),
}

impl VectorPenHoverKind {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::CloseStart => "close",
            Self::AddAnchor { .. } => "add",
            Self::DeleteAnchor(_) => "delete",
            Self::ConvertAnchor(_) => "convert",
            Self::SelectAnchor(_) | Self::SelectHandle(_, _) => "select",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum VectorPenDragState {
    /// Placing a new anchor (or closing onto anchor 0) and optionally pulling handles.
    CreateAndPull {
        index: usize,
        closing: bool,
        start_mouse: Point2,
        last_mouse: Point2,
        pulled: bool,
        alt_broke: bool,
    },
    /// Moving an anchor (and its handles) with Cmd/Ctrl or right after inserting.
    MoveAnchor {
        index: usize,
        start_mouse: Point2,
        orig_pos: Point2,
        orig_in: Option<Point2>,
        orig_out: Option<Point2>,
    },
    /// Moving a specific handle endpoint (`is_out == true` for `handle_out`).
    MoveHandle {
        index: usize,
        is_out: bool,
        break_symmetry: bool,
    },
    /// Alt-dragging an existing anchor to convert it (click retracts handles; drag pulls symmetric handles).
    ConvertAnchor {
        index: usize,
        start_mouse: Point2,
        pulled: bool,
        retract_only_outgoing: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VectorPenUpOutcome {
    /// True if this pointer-up finished a closing stroke on anchor 0.
    pub just_closed: bool,
    /// True if any path geometry changed.
    pub changed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VectorPenState {
    pub anchors: Vec<VectorPenAnchor>,
    pub closed: bool,
    pub selected_anchor: Option<usize>,
    pub hover_pos: Option<Point2>,
    pub hover_kind: VectorPenHoverKind,
    pub drag: Option<VectorPenDragState>,
}

impl Default for VectorPenHoverKind {
    fn default() -> Self {
        Self::None
    }
}

#[inline]
fn is_direct_select_mod(modifiers: u32) -> bool {
    (modifiers & (MOD_CTRL | MOD_META)) != 0
}

#[inline]
fn is_alt_mod(modifiers: u32) -> bool {
    (modifiers & MOD_ALT) != 0
}

#[inline]
fn is_shift_mod(modifiers: u32) -> bool {
    (modifiers & MOD_SHIFT) != 0
}

#[inline]
fn is_space_mod(modifiers: u32) -> bool {
    (modifiers & MOD_SPACE) != 0
}

/// Constrain `target` relative to `origin` onto the nearest 45° axis.
pub fn snap_angle_45(origin: Point2, target: Point2) -> Point2 {
    let dx = target.x - origin.x;
    let dy = target.y - origin.y;
    let dist = dx.hypot(dy);
    if dist < 1e-6 {
        return origin;
    }
    let angle = dy.atan2(dx);
    let step = std::f64::consts::FRAC_PI_4;
    let snapped = (angle / step).round() * step;
    Point2::new(
        origin.x + dist * snapped.cos(),
        origin.y + dist * snapped.sin(),
    )
}

#[inline]
pub fn eval_cubic(p0: Point2, c1: Point2, c2: Point2, p3: Point2, t: f64) -> Point2 {
    let u = 1.0 - t;
    let uu = u * u;
    let uuu = uu * u;
    let tt = t * t;
    let ttt = tt * t;
    Point2::new(
        uuu * p0.x + 3.0 * uu * t * c1.x + 3.0 * u * tt * c2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * c1.y + 3.0 * u * tt * c2.y + ttt * p3.y,
    )
}

/// Sample a single cubic Bézier segment into points (including `p0` only if `include_start`).
pub fn sample_cubic_segment(
    p0: Point2,
    c1: Point2,
    c2: Point2,
    p3: Point2,
    step_px: f64,
    include_start: bool,
    out: &mut Vec<Point2>,
) {
    // Straight segment fast path
    let c1_d = p0.distance(c1);
    let c2_d = p3.distance(c2);
    if c1_d < 1e-3 && c2_d < 1e-3 {
        if include_start {
            out.push(p0);
        }
        out.push(p3);
        return;
    }
    let chord = p0.distance(p3);
    let hull = c1_d + c1.distance(c2) + c2_d;
    let approx_len = (chord + hull) * 0.5;
    let step = step_px.max(0.75);
    let steps = ((approx_len / step).ceil() as usize).clamp(8, 256);
    let start_i = if include_start { 0 } else { 1 };
    for i in start_i..=steps {
        let t = i as f64 / steps as f64;
        out.push(eval_cubic(p0, c1, c2, p3, t));
    }
}

/// Closest point and parameter `t` on a cubic Bézier segment (coarse + local refinement).
fn closest_point_on_cubic(
    p0: Point2,
    c1: Point2,
    c2: Point2,
    p3: Point2,
    target: Point2,
) -> (f64, Point2, f64) {
    const SAMPLES: usize = 32;
    let mut best_t = 0.5;
    let mut best_pt = eval_cubic(p0, c1, c2, p3, 0.5);
    let mut best_d = best_pt.distance(target);
    for i in 1..SAMPLES {
        let t = i as f64 / SAMPLES as f64;
        let pt = eval_cubic(p0, c1, c2, p3, t);
        let d = pt.distance(target);
        if d < best_d {
            best_d = d;
            best_t = t;
            best_pt = pt;
        }
    }
    // Golden-section / bisection local refinement
    let mut lo = (best_t - 1.0 / SAMPLES as f64).max(0.02);
    let mut hi = (best_t + 1.0 / SAMPLES as f64).min(0.98);
    for _ in 0..10 {
        let m1 = lo + (hi - lo) / 3.0;
        let m2 = hi - (hi - lo) / 3.0;
        let p1 = eval_cubic(p0, c1, c2, p3, m1);
        let p2 = eval_cubic(p0, c1, c2, p3, m2);
        let d1 = p1.distance(target);
        let d2 = p2.distance(target);
        if d1 < d2 {
            hi = m2;
            if d1 < best_d {
                best_d = d1;
                best_t = m1;
                best_pt = p1;
            }
        } else {
            lo = m1;
            if d2 < best_d {
                best_d = d2;
                best_t = m2;
                best_pt = p2;
            }
        }
    }
    (best_t, best_pt, best_d)
}

impl VectorPenState {
    pub fn is_empty(&self) -> bool {
        self.anchors.is_empty()
    }

    pub fn anchor_count(&self) -> usize {
        self.anchors.len()
    }

    pub fn clear(&mut self) {
        self.anchors.clear();
        self.closed = false;
        self.selected_anchor = None;
        self.hover_kind = VectorPenHoverKind::None;
        self.drag = None;
    }

    pub fn segment_count(&self) -> usize {
        let n = self.anchors.len();
        if n < 2 {
            0
        } else if self.closed {
            n
        } else {
            n - 1
        }
    }

    fn segment_endpoints(&self, seg: usize) -> Option<(usize, usize)> {
        let n = self.anchors.len();
        if seg >= self.segment_count() {
            return None;
        }
        let i0 = seg;
        let i1 = (seg + 1) % n;
        Some((i0, i1))
    }

    fn segment_cubic(&self, seg: usize) -> Option<(Point2, Point2, Point2, Point2)> {
        let (i0, i1) = self.segment_endpoints(seg)?;
        let a = &self.anchors[i0];
        let b = &self.anchors[i1];
        let c1 = a.handle_out.unwrap_or(a.pos);
        let c2 = b.handle_in.unwrap_or(b.pos);
        Some((a.pos, c1, c2, b.pos))
    }

    /// Sample the full path into a dense polyline suitable for overlay rendering,
    /// brush stroking, polygon fill, or selection rasterization.
    pub fn sample_path_points(&self, step_px: f64) -> Vec<Point2> {
        let segs = self.segment_count();
        if segs == 0 {
            return self.anchors.iter().map(|a| a.pos).collect();
        }
        let mut out = Vec::with_capacity(segs * 16 + 1);
        for seg in 0..segs {
            if let Some((p0, c1, c2, p3)) = self.segment_cubic(seg) {
                sample_cubic_segment(p0, c1, c2, p3, step_px, seg == 0, &mut out);
            }
        }
        out
    }

    /// Sample the Photoshop rubber-band preview curve from the last anchor to `hover_pos`.
    pub fn sample_rubber_band(&self, enabled: bool, step_px: f64) -> Vec<Point2> {
        if !enabled || self.closed || self.drag.is_some() || self.anchors.is_empty() {
            return Vec::new();
        }
        let Some(hover) = self.hover_pos else {
            return Vec::new();
        };
        let last = self.anchors.last().unwrap();
        let target = if matches!(self.hover_kind, VectorPenHoverKind::CloseStart) {
            self.anchors[0].pos
        } else {
            hover
        };
        let c1 = last.handle_out.unwrap_or(last.pos);
        let c2 = if matches!(self.hover_kind, VectorPenHoverKind::CloseStart) {
            self.anchors[0].handle_in.unwrap_or(target)
        } else {
            target
        };
        let mut out = Vec::with_capacity(24);
        sample_cubic_segment(last.pos, c1, c2, target, step_px, true, &mut out);
        out
    }

    /// Determine which handles are currently visible (PS shows handles for the selected anchor
    /// plus the facing handles of its immediate neighbors).
    pub fn visible_handles(&self) -> Vec<(usize, bool, Point2)> {
        let n = self.anchors.len();
        if n == 0 {
            return Vec::new();
        }
        let active = self.selected_anchor.unwrap_or(n - 1).min(n - 1);
        let mut res = Vec::new();
        let a = &self.anchors[active];
        if let Some(hin) = a.handle_in {
            res.push((active, false, hin));
        }
        if let Some(hout) = a.handle_out {
            res.push((active, true, hout));
        }
        // Previous anchor's outgoing handle
        if active > 0 {
            let prev = active - 1;
            if let Some(hout) = self.anchors[prev].handle_out {
                res.push((prev, true, hout));
            }
        } else if self.closed && n > 1 {
            let prev = n - 1;
            if let Some(hout) = self.anchors[prev].handle_out {
                res.push((prev, true, hout));
            }
        }
        // Next anchor's incoming handle
        if active + 1 < n {
            let next = active + 1;
            if let Some(hin) = self.anchors[next].handle_in {
                res.push((next, false, hin));
            }
        } else if self.closed && n > 1 {
            let next = 0;
            if let Some(hin) = self.anchors[next].handle_in {
                res.push((next, false, hin));
            }
        }
        res
    }

    pub fn hit_test_anchor(&self, pos: Point2, zoom: f64) -> Option<usize> {
        let thresh = ANCHOR_HIT_PX / zoom.max(0.05);
        let mut best: Option<(usize, f64)> = None;
        for (i, a) in self.anchors.iter().enumerate() {
            let d = a.pos.distance(pos);
            if d <= thresh && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    }

    pub fn hit_test_handle(&self, pos: Point2, zoom: f64) -> Option<(usize, bool)> {
        let thresh = HANDLE_HIT_PX / zoom.max(0.05);
        let mut best: Option<(usize, bool, f64)> = None;
        for (idx, is_out, hpos) in self.visible_handles() {
            let d = hpos.distance(pos);
            if d <= thresh && best.map(|(_, _, bd)| d < bd).unwrap_or(true) {
                best = Some((idx, is_out, d));
            }
        }
        best.map(|(idx, is_out, _)| (idx, is_out))
    }

    pub fn hit_test_segment(&self, pos: Point2, zoom: f64) -> Option<(usize, f64, Point2)> {
        let thresh = SEGMENT_HIT_PX / zoom.max(0.05);
        let segs = self.segment_count();
        let mut best: Option<(usize, f64, Point2, f64)> = None;
        for seg in 0..segs {
            if let Some((p0, c1, c2, p3)) = self.segment_cubic(seg) {
                let (t, pt, d) = closest_point_on_cubic(p0, c1, c2, p3, pos);
                if d <= thresh && best.map(|(_, _, _, bd)| d < bd).unwrap_or(true) {
                    best = Some((seg, t, pt, d));
                }
            }
        }
        best.map(|(seg, t, pt, _)| (seg, t, pt))
    }

    /// Exact de Casteljau subdivision of segment `seg` at parameter `t`, preserving the
    /// exact cubic curve shape with zero drift. Returns the newly inserted anchor index.
    pub fn insert_anchor_de_casteljau(&mut self, seg: usize, t: f64) -> Option<usize> {
        let (i0, i1) = self.segment_endpoints(seg)?;
        let (p0, c1, c2, p3) = self.segment_cubic(seg)?;
        let t = t.clamp(0.01, 0.99);
        let q0 = p0.lerp(c1, t);
        let q1 = c1.lerp(c2, t);
        let q2 = c2.lerp(p3, t);
        let r0 = q0.lerp(q1, t);
        let r1 = q1.lerp(q2, t);
        let s = r0.lerp(r1, t);

        let had_curve = p0.distance(c1) > 1e-3 || p3.distance(c2) > 1e-3;
        if had_curve {
            self.anchors[i0].handle_out = Some(q0);
            self.anchors[i1].handle_in = Some(q2);
        }
        let new_anchor = if had_curve {
            VectorPenAnchor {
                pos: s,
                handle_in: Some(r0),
                handle_out: Some(r1),
                broken: false,
            }
        } else {
            VectorPenAnchor::corner(s)
        };
        let insert_idx = if seg + 1 == self.anchors.len() && self.closed {
            self.anchors.len()
        } else {
            i0 + 1
        };
        self.anchors.insert(insert_idx, new_anchor);
        self.selected_anchor = Some(insert_idx);
        Some(insert_idx)
    }

    pub fn delete_anchor(&mut self, index: usize) -> bool {
        if index >= self.anchors.len() {
            return false;
        }
        self.anchors.remove(index);
        if self.anchors.len() < 2 {
            self.closed = false;
        }
        if self.anchors.is_empty() {
            self.selected_anchor = None;
        } else {
            let next_sel = index.saturating_sub(1).min(self.anchors.len() - 1);
            self.selected_anchor = Some(next_sel);
        }
        true
    }

    /// Delete the selected anchor (or last anchor if none selected). Returns true if modified.
    pub fn delete_selected_or_last(&mut self) -> bool {
        if self.anchors.is_empty() {
            return false;
        }
        let idx = self
            .selected_anchor
            .filter(|&i| i < self.anchors.len())
            .unwrap_or(self.anchors.len() - 1);
        self.delete_anchor(idx)
    }

    /// Refresh hover cursor state for PS-style visual indicators (`o`, `+`, `-`, `^`, select).
    pub fn update_hover(
        &mut self,
        pos: Point2,
        zoom: f64,
        modifiers: u32,
        auto_add_delete: bool,
    ) -> bool {
        let prev_pos = self.hover_pos;
        let prev_kind = self.hover_kind.clone();
        self.hover_pos = Some(pos);

        if self.drag.is_some() {
            return prev_pos != self.hover_pos;
        }

        let new_kind = if is_direct_select_mod(modifiers) {
            if let Some((idx, is_out)) = self.hit_test_handle(pos, zoom) {
                VectorPenHoverKind::SelectHandle(idx, is_out)
            } else if let Some(idx) = self.hit_test_anchor(pos, zoom) {
                VectorPenHoverKind::SelectAnchor(idx)
            } else {
                VectorPenHoverKind::None
            }
        } else if is_alt_mod(modifiers) {
            if let Some((idx, is_out)) = self.hit_test_handle(pos, zoom) {
                VectorPenHoverKind::SelectHandle(idx, is_out)
            } else if let Some(idx) = self.hit_test_anchor(pos, zoom) {
                VectorPenHoverKind::ConvertAnchor(idx)
            } else {
                VectorPenHoverKind::None
            }
        } else if !self.closed
            && self.anchors.len() >= 2
            && self.hit_test_anchor(pos, zoom) == Some(0)
        {
            VectorPenHoverKind::CloseStart
        } else if auto_add_delete {
            if let Some(idx) = self.hit_test_anchor(pos, zoom) {
                let is_open_tail = !self.closed && idx + 1 == self.anchors.len();
                if is_open_tail {
                    VectorPenHoverKind::None
                } else {
                    VectorPenHoverKind::DeleteAnchor(idx)
                }
            } else if let Some((segment, t, point)) = self.hit_test_segment(pos, zoom) {
                VectorPenHoverKind::AddAnchor { segment, t, point }
            } else {
                VectorPenHoverKind::None
            }
        } else {
            VectorPenHoverKind::None
        };

        self.hover_kind = new_kind;
        prev_pos != self.hover_pos || prev_kind != self.hover_kind
    }

    /// Handle pointer down with full Photoshop Pen Tool semantics.
    pub fn pointer_down(
        &mut self,
        pos: Point2,
        zoom: f64,
        modifiers: u32,
        auto_add_delete: bool,
    ) -> bool {
        self.hover_pos = Some(pos);

        // 1. Cmd/Ctrl held -> Temporary Direct Selection Tool (move handles or anchors)
        if is_direct_select_mod(modifiers) {
            if let Some((idx, is_out)) = self.hit_test_handle(pos, zoom) {
                self.selected_anchor = Some(idx);
                self.drag = Some(VectorPenDragState::MoveHandle {
                    index: idx,
                    is_out,
                    break_symmetry: is_alt_mod(modifiers) || self.anchors[idx].broken,
                });
                return true;
            }
            if let Some(idx) = self.hit_test_anchor(pos, zoom) {
                self.selected_anchor = Some(idx);
                let a = &self.anchors[idx];
                self.drag = Some(VectorPenDragState::MoveAnchor {
                    index: idx,
                    start_mouse: pos,
                    orig_pos: a.pos,
                    orig_in: a.handle_in,
                    orig_out: a.handle_out,
                });
                return true;
            }
            self.selected_anchor = None;
            return true;
        }

        // 2. Alt/Option held -> Temporary Convert Point Tool
        if is_alt_mod(modifiers) {
            if let Some((idx, is_out)) = self.hit_test_handle(pos, zoom) {
                self.selected_anchor = Some(idx);
                self.anchors[idx].broken = true;
                self.drag = Some(VectorPenDragState::MoveHandle {
                    index: idx,
                    is_out,
                    break_symmetry: true,
                });
                return true;
            }
            if let Some(idx) = self.hit_test_anchor(pos, zoom) {
                self.selected_anchor = Some(idx);
                let is_open_tail = !self.closed && idx + 1 == self.anchors.len();
                self.drag = Some(VectorPenDragState::ConvertAnchor {
                    index: idx,
                    start_mouse: pos,
                    pulled: false,
                    retract_only_outgoing: is_open_tail && self.anchors[idx].handle_out.is_some(),
                });
                return true;
            }
        }

        // 3. Click start anchor on open path (>= 2 anchors) -> Close path (drag pulls closing handles!)
        if !self.closed && self.anchors.len() >= 2 && self.hit_test_anchor(pos, zoom) == Some(0) {
            self.closed = true;
            self.selected_anchor = Some(0);
            self.hover_kind = VectorPenHoverKind::None;
            self.drag = Some(VectorPenDragState::CreateAndPull {
                index: 0,
                closing: true,
                start_mouse: pos,
                last_mouse: pos,
                pulled: false,
                alt_broke: false,
            });
            return true;
        }

        // 4. Auto Add/Delete Anchor on existing path
        if auto_add_delete {
            if let Some(idx) = self.hit_test_anchor(pos, zoom) {
                let is_open_tail = !self.closed && idx + 1 == self.anchors.len();
                if !is_open_tail {
                    self.delete_anchor(idx);
                    self.hover_kind = VectorPenHoverKind::None;
                    return true;
                }
            } else if let Some((seg, t, _pt)) = self.hit_test_segment(pos, zoom) {
                if let Some(new_idx) = self.insert_anchor_de_casteljau(seg, t) {
                    let a = &self.anchors[new_idx];
                    self.drag = Some(VectorPenDragState::MoveAnchor {
                        index: new_idx,
                        start_mouse: pos,
                        orig_pos: a.pos,
                        orig_in: a.handle_in,
                        orig_out: a.handle_out,
                    });
                    self.hover_kind = VectorPenHoverKind::None;
                    return true;
                }
            }
        }

        // 5. Clicking on a closed path outside anchors/segments starts a fresh path
        if self.closed {
            self.clear();
        }

        // 6. Place new anchor (with Shift 45° alignment relative to previous anchor)
        let anchor_pos = if is_shift_mod(modifiers) {
            if let Some(prev) = self.anchors.last() {
                snap_angle_45(prev.pos, pos)
            } else {
                pos
            }
        } else {
            pos
        };
        let new_idx = self.anchors.len();
        self.anchors.push(VectorPenAnchor::corner(anchor_pos));
        self.selected_anchor = Some(new_idx);
        self.hover_kind = VectorPenHoverKind::None;
        self.drag = Some(VectorPenDragState::CreateAndPull {
            index: new_idx,
            closing: false,
            start_mouse: pos,
            last_mouse: pos,
            pulled: false,
            alt_broke: false,
        });
        true
    }

    /// Handle pointer drag with PS Spacebar-move, Shift-45°, Alt-break symmetry, and Direct Selection.
    pub fn pointer_move(&mut self, pos: Point2, zoom: f64, modifiers: u32) -> bool {
        self.hover_pos = Some(pos);
        let Some(drag) = self.drag.clone() else {
            return false;
        };
        let act_thresh = DRAG_ACTIVATION_PX / zoom.max(0.05);

        match drag {
            VectorPenDragState::CreateAndPull {
                index,
                closing,
                start_mouse,
                last_mouse,
                mut pulled,
                mut alt_broke,
            } => {
                if index >= self.anchors.len() {
                    self.drag = None;
                    return false;
                }
                // PS Spacebar trick: hold Space while placing/dragging an anchor to reposition it in place!
                if is_space_mod(modifiers) && !closing {
                    let dx = pos.x - last_mouse.x;
                    let dy = pos.y - last_mouse.y;
                    let a = &mut self.anchors[index];
                    a.pos = Point2::new(a.pos.x + dx, a.pos.y + dy);
                    if let Some(hin) = a.handle_in.as_mut() {
                        hin.x += dx;
                        hin.y += dy;
                    }
                    if let Some(hout) = a.handle_out.as_mut() {
                        hout.x += dx;
                        hout.y += dy;
                    }
                    self.drag = Some(VectorPenDragState::CreateAndPull {
                        index,
                        closing,
                        start_mouse: Point2::new(start_mouse.x + dx, start_mouse.y + dy),
                        last_mouse: pos,
                        pulled,
                        alt_broke,
                    });
                    return true;
                }

                let anchor_pos = self.anchors[index].pos;
                if !pulled && pos.distance(start_mouse) < act_thresh {
                    return false;
                }
                pulled = true;
                let target = if is_shift_mod(modifiers) {
                    snap_angle_45(anchor_pos, pos)
                } else {
                    pos
                };
                let dx = target.x - anchor_pos.x;
                let dy = target.y - anchor_pos.y;
                if is_alt_mod(modifiers) {
                    alt_broke = true;
                }
                let a = &mut self.anchors[index];
                if alt_broke {
                    // Alt while dragging breaks symmetry and steers only the outgoing handle
                    a.broken = true;
                    a.handle_out = Some(target);
                } else {
                    a.handle_out = Some(target);
                    a.handle_in = Some(Point2::new(anchor_pos.x - dx, anchor_pos.y - dy));
                    a.broken = false;
                }
                self.drag = Some(VectorPenDragState::CreateAndPull {
                    index,
                    closing,
                    start_mouse,
                    last_mouse: pos,
                    pulled,
                    alt_broke,
                });
                true
            }
            VectorPenDragState::MoveAnchor {
                index,
                start_mouse,
                orig_pos,
                orig_in,
                orig_out,
            } => {
                if index >= self.anchors.len() {
                    self.drag = None;
                    return false;
                }
                let target = if is_shift_mod(modifiers) {
                    snap_angle_45(start_mouse, pos)
                } else {
                    pos
                };
                let dx = target.x - start_mouse.x;
                let dy = target.y - start_mouse.y;
                let a = &mut self.anchors[index];
                a.pos = Point2::new(orig_pos.x + dx, orig_pos.y + dy);
                a.handle_in = orig_in.map(|p| Point2::new(p.x + dx, p.y + dy));
                a.handle_out = orig_out.map(|p| Point2::new(p.x + dx, p.y + dy));
                true
            }
            VectorPenDragState::MoveHandle {
                index,
                is_out,
                mut break_symmetry,
            } => {
                if index >= self.anchors.len() {
                    self.drag = None;
                    return false;
                }
                if is_alt_mod(modifiers) {
                    break_symmetry = true;
                }
                let anchor_pos = self.anchors[index].pos;
                let target = if is_shift_mod(modifiers) {
                    snap_angle_45(anchor_pos, pos)
                } else {
                    pos
                };
                let a = &mut self.anchors[index];
                if break_symmetry {
                    a.broken = true;
                }
                if is_out {
                    a.handle_out = Some(target);
                    if !a.broken {
                        // Mirror opposite handle angle while preserving opposite length if present (PS Direct Selection behavior)
                        let dx = target.x - anchor_pos.x;
                        let dy = target.y - anchor_pos.y;
                        let len = dx.hypot(dy);
                        if len > 1e-6 {
                            let opp_len = a
                                .handle_in
                                .map(|h| anchor_pos.distance(h))
                                .filter(|&l| l > 1e-3)
                                .unwrap_or(len);
                            a.handle_in = Some(Point2::new(
                                anchor_pos.x - dx / len * opp_len,
                                anchor_pos.y - dy / len * opp_len,
                            ));
                        }
                    }
                } else {
                    a.handle_in = Some(target);
                    if !a.broken {
                        let dx = target.x - anchor_pos.x;
                        let dy = target.y - anchor_pos.y;
                        let len = dx.hypot(dy);
                        if len > 1e-6 {
                            let opp_len = a
                                .handle_out
                                .map(|h| anchor_pos.distance(h))
                                .filter(|&l| l > 1e-3)
                                .unwrap_or(len);
                            a.handle_out = Some(Point2::new(
                                anchor_pos.x - dx / len * opp_len,
                                anchor_pos.y - dy / len * opp_len,
                            ));
                        }
                    }
                }
                self.drag = Some(VectorPenDragState::MoveHandle {
                    index,
                    is_out,
                    break_symmetry,
                });
                true
            }
            VectorPenDragState::ConvertAnchor {
                index,
                start_mouse,
                mut pulled,
                retract_only_outgoing,
            } => {
                if index >= self.anchors.len() {
                    self.drag = None;
                    return false;
                }
                if !pulled && pos.distance(start_mouse) < act_thresh {
                    return false;
                }
                pulled = true;
                let anchor_pos = self.anchors[index].pos;
                let target = if is_shift_mod(modifiers) {
                    snap_angle_45(anchor_pos, pos)
                } else {
                    pos
                };
                let dx = target.x - anchor_pos.x;
                let dy = target.y - anchor_pos.y;
                let a = &mut self.anchors[index];
                a.handle_out = Some(target);
                a.handle_in = Some(Point2::new(anchor_pos.x - dx, anchor_pos.y - dy));
                a.broken = false;
                self.drag = Some(VectorPenDragState::ConvertAnchor {
                    index,
                    start_mouse,
                    pulled,
                    retract_only_outgoing,
                });
                true
            }
        }
    }

    pub fn pointer_up(&mut self) -> VectorPenUpOutcome {
        let Some(drag) = self.drag.take() else {
            return VectorPenUpOutcome::default();
        };
        match drag {
            VectorPenDragState::CreateAndPull { closing, .. } => VectorPenUpOutcome {
                just_closed: closing,
                changed: true,
            },
            VectorPenDragState::ConvertAnchor {
                index,
                pulled,
                retract_only_outgoing,
                ..
            } => {
                if !pulled && index < self.anchors.len() {
                    let a = &mut self.anchors[index];
                    if retract_only_outgoing {
                        // Classic PS Alt-click on active tail anchor: break & remove outgoing handle!
                        a.handle_out = None;
                        a.broken = true;
                    } else {
                        // Alt-click on any smooth anchor: convert to sharp corner anchor
                        a.handle_in = None;
                        a.handle_out = None;
                        a.broken = false;
                    }
                }
                VectorPenUpOutcome {
                    just_closed: false,
                    changed: true,
                }
            }
            VectorPenDragState::MoveAnchor { .. } | VectorPenDragState::MoveHandle { .. } => {
                VectorPenUpOutcome {
                    just_closed: false,
                    changed: true,
                }
            }
        }
    }

    pub fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// Serialize compact overlay payload consumed by all 5 native canvas renderers.
    pub fn to_overlay_json(&self, tool_active: bool, rubber_band: bool) -> Value {
        if self.anchors.is_empty() && !tool_active {
            return Value::Null;
        }
        let n = self.anchors.len();
        let active_sel = self.selected_anchor.map(|i| i.min(n.saturating_sub(1)));
        let vis = self.visible_handles();

        let anchors_json: Vec<Value> = self
            .anchors
            .iter()
            .enumerate()
            .map(|(idx, a)| {
                let show_in = vis.iter().any(|&(vi, is_out, _)| vi == idx && !is_out);
                let show_out = vis.iter().any(|&(vi, is_out, _)| vi == idx && is_out);
                json!({
                    "pos": [a.pos.x, a.pos.y],
                    "in": if show_in { a.handle_in.map(|p| [p.x, p.y]) } else { None },
                    "out": if show_out { a.handle_out.map(|p| [p.x, p.y]) } else { None },
                    "selected": active_sel == Some(idx),
                })
            })
            .collect();

        let curve_pts: Vec<[f64; 2]> = self
            .sample_path_points(2.5)
            .into_iter()
            .map(|p| [p.x, p.y])
            .collect();

        let rubber_pts: Vec<[f64; 2]> = if tool_active {
            self.sample_rubber_band(rubber_band, 3.0)
                .into_iter()
                .map(|p| [p.x, p.y])
                .collect()
        } else {
            Vec::new()
        };

        let hover_point = match &self.hover_kind {
            VectorPenHoverKind::CloseStart => self.anchors.first().map(|a| [a.pos.x, a.pos.y]),
            VectorPenHoverKind::AddAnchor { point, .. } => Some([point.x, point.y]),
            VectorPenHoverKind::DeleteAnchor(i)
            | VectorPenHoverKind::ConvertAnchor(i)
            | VectorPenHoverKind::SelectAnchor(i) => {
                self.anchors.get(*i).map(|a| [a.pos.x, a.pos.y])
            }
            VectorPenHoverKind::SelectHandle(i, is_out) => self.anchors.get(*i).and_then(|a| {
                let h = if *is_out { a.handle_out } else { a.handle_in };
                h.map(|p| [p.x, p.y])
            }),
            VectorPenHoverKind::None => None,
        };

        json!({
            "active": tool_active || !self.anchors.is_empty(),
            "closed": self.closed,
            "selected": active_sel,
            "anchors": anchors_json,
            "curve_points": curve_pts,
            "rubber_points": rubber_pts,
            "hover_kind": self.hover_kind.tag(),
            "hover_point": hover_point,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_drag_pull_and_alt_break_outgoing_handle() {
        let mut pen = VectorPenState::default();
        // Place anchor 0 and pull symmetric handles
        pen.pointer_down(Point2::new(100.0, 100.0), 1.0, 0, true);
        pen.pointer_move(Point2::new(150.0, 100.0), 1.0, 0);
        pen.pointer_up();
        assert_eq!(pen.anchors.len(), 1);
        assert_eq!(pen.anchors[0].handle_out, Some(Point2::new(150.0, 100.0)));
        assert_eq!(pen.anchors[0].handle_in, Some(Point2::new(50.0, 100.0)));

        // Alt-click on the active tail anchor retracts ONLY handle_out (PS corner-out!)
        pen.pointer_down(Point2::new(100.0, 100.0), 1.0, MOD_ALT, true);
        pen.pointer_up();
        assert_eq!(pen.anchors[0].handle_out, None);
        assert_eq!(pen.anchors[0].handle_in, Some(Point2::new(50.0, 100.0)));
        assert!(pen.anchors[0].broken);
    }

    #[test]
    fn de_casteljau_insert_preserves_exact_cubic_curve() {
        let mut pen = VectorPenState::default();
        pen.anchors.push(VectorPenAnchor {
            pos: Point2::new(0.0, 0.0),
            handle_in: None,
            handle_out: Some(Point2::new(40.0, 120.0)),
            broken: false,
        });
        pen.anchors.push(VectorPenAnchor {
            pos: Point2::new(200.0, 0.0),
            handle_in: Some(Point2::new(160.0, -80.0)),
            handle_out: None,
            broken: false,
        });
        let orig_mid = eval_cubic(
            pen.anchors[0].pos,
            pen.anchors[0].handle_out.unwrap(),
            pen.anchors[1].handle_in.unwrap(),
            pen.anchors[1].pos,
            0.35,
        );
        let orig_quarter = eval_cubic(
            pen.anchors[0].pos,
            pen.anchors[0].handle_out.unwrap(),
            pen.anchors[1].handle_in.unwrap(),
            pen.anchors[1].pos,
            0.175,
        );

        let inserted = pen.insert_anchor_de_casteljau(0, 0.35).unwrap();
        assert_eq!(inserted, 1);
        assert_eq!(pen.anchors.len(), 3);
        assert!(pen.anchors[1].pos.distance(orig_mid) < 1e-6);

        // Midpoint of first sub-segment (t=0.5 of [0, 0.35]) must equal original t=0.175
        let sub_mid = eval_cubic(
            pen.anchors[0].pos,
            pen.anchors[0].handle_out.unwrap(),
            pen.anchors[1].handle_in.unwrap(),
            pen.anchors[1].pos,
            0.5,
        );
        assert!(sub_mid.distance(orig_quarter) < 1e-6);
    }

    #[test]
    fn spacebar_moves_anchor_during_creation_and_click_start_closes() {
        let mut pen = VectorPenState::default();
        pen.pointer_down(Point2::new(50.0, 50.0), 1.0, 0, true);
        pen.pointer_move(Point2::new(70.0, 50.0), 1.0, 0);
        // Hold Space and shift by (+10, +20)
        pen.pointer_move(Point2::new(80.0, 70.0), 1.0, MOD_SPACE);
        pen.pointer_up();
        assert!((pen.anchors[0].pos.x - 60.0).abs() < 1e-6);
        assert!((pen.anchors[0].pos.y - 70.0).abs() < 1e-6);
        assert!((pen.anchors[0].handle_out.unwrap().x - 80.0).abs() < 1e-6);

        // Place second anchor and close back on start anchor
        pen.pointer_down(Point2::new(200.0, 70.0), 1.0, 0, true);
        pen.pointer_up();
        pen.pointer_down(Point2::new(60.0, 70.0), 1.0, 0, true);
        let outcome = pen.pointer_up();
        assert!(pen.closed);
        assert!(outcome.just_closed);
    }
}
