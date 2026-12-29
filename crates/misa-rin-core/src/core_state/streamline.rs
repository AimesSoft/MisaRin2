//! Real-time streamline. A closed fitting window seals the corresponding ink;
//! only the remaining Hermite spans and the predicted tip are drawn for a frame.
use super::{
    ActiveStrokeSession, BrushDrawParams, CoreState, CubicSmoothSample, LiveDocument,
    MonotonicInstant, Point2,
};
use std::ops::Range;

const WINDOW_MS: f64 = 44.0;
const PREDICTION_LIFETIME_MS: f64 = 32.0;

// Even the 6x6 sample grid can miss a fading nib at a pixel corner.
// Use a half-pixel wide provisional line, or reach the closest pixel
// center when antialiasing is off.
pub(super) fn preview_tip_radius(params: BrushDrawParams) -> f32 {
    if params.antialias_level == 0 {
        0.75
    } else {
        0.25
    }
}

// Multiple contacts may share a millisecond stamp or a coarser driver tick.
// Return a positive duration for *each* packet immediately. Once a tick ends,
// use all its packets to estimate the period, not the full tick per packet.
#[derive(Clone, Default)]
struct PacketClock {
    repeated: u32,
    elapsed_ms: f64,
    packets: f64,
    full_tick_seen: bool,
    grouped_ticks_left: u8,
}

impl PacketClock {
    fn step(&mut self, raw_ms: f64) -> f64 {
        const TICK_MS: f64 = 16.0; // A 15.625 ms system tick rounded to whole ms.
        if !raw_ms.is_finite() || raw_ms <= 0.05 {
            self.repeated = self.repeated.saturating_add(1);
            let period = if self.packets > 0.0 {
                self.elapsed_ms / self.packets
            } else {
                4.0
            };
            // Contact can begin partway through the first tick. Limit the
            // extrapolation as more samples arrive than the old rate predicts.
            let span = if self.full_tick_seen {
                TICK_MS
            } else {
                TICK_MS * 0.5
            };
            return period.min(span / f64::from(self.repeated)).max(1.0);
        }
        if raw_ms > TICK_MS * 1.5 {
            // A pause should neither stretch nor compress subsequent samples.
            *self = Self::default();
            return raw_ms.min(140.0);
        }

        let count = 1.0 + f64::from(std::mem::take(&mut self.repeated));
        // Ticks near the sampling period may alternate between one and two
        // contacts. Switch back to raw time after three ungrouped ticks.
        self.grouped_ticks_left = if count > 1.0 {
            3
        } else {
            self.grouped_ticks_left.saturating_sub(1)
        };
        let previous = self.elapsed_ms / self.packets.max(1.0);
        // A quantized tick can differ by one packet and one millisecond.
        // Average over about eight ticks, dropping the partial first interval
        // and restarting immediately when the device changes its report rate.
        let consistent = (raw_ms - count * previous).abs() <= previous + 1.0;
        let retain = if self.full_tick_seen && consistent {
            0.875
        } else {
            0.0
        };
        self.full_tick_seen = self.packets > 0.0;
        self.elapsed_ms = retain * self.elapsed_ms + raw_ms;
        self.packets = retain * self.packets + count;
        if self.grouped_ticks_left == 0 {
            raw_ms.max(1.0)
        } else {
            (self.elapsed_ms / self.packets).max(1.0)
        }
    }

    fn steady_interval(&self) -> f64 {
        if self.packets > 0.0 {
            (self.elapsed_ms / self.packets).clamp(1.0, 140.0)
        } else {
            4.0
        }
    }
}

#[derive(Clone)]
pub(crate) struct LiveStreamline {
    points: Vec<CubicSmoothSample>,
    fixed: usize,
    zoom: f64,
    arrival: MonotonicInstant,
    clock: PacketClock,
}

impl LiveStreamline {
    pub(super) fn new(zoom: f64) -> Self {
        Self {
            points: Vec::new(),
            fixed: 0,
            zoom: zoom.clamp(0.05, 64.0),
            arrival: MonotonicInstant::now(),
            clock: PacketClock::default(),
        }
    }

    pub(super) fn packet_interval(&mut self, raw_ms: f64) -> f64 {
        self.clock.step(raw_ms)
    }

    pub(super) fn steady_interval(&self) -> f64 {
        self.clock.steady_interval()
    }

    pub(super) fn update_contact(&mut self, sample: CubicSmoothSample) {
        if let Some(last) = self.points.last_mut() {
            *last = sample;
        }
    }

    pub(super) fn may_touch_canvas(
        &self,
        core: &CoreState,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if self.points.is_empty() {
            return core.stroke_point_may_touch_canvas(
                session,
                params,
                session.last_point,
                session.last_radius,
                0.0,
            );
        }
        let mut max_seg = 0.0f64;
        for pair in self.points.windows(2) {
            let d = pair[0].pos.distance(pair[1].pos);
            if d.is_finite() {
                max_seg = max_seg.max(d);
            }
        }
        // Cover local regression correction (<= 12/zoom), streamline prediction
        // ahead (<= 20/zoom), and Hermite cubic arm bulge (<= seg/3).
        let extra_margin = (20.0 + 12.0) / self.zoom + max_seg / 3.0;
        core.stroke_samples_may_touch_canvas(session, params, &self.points, extra_margin)
    }

    fn fit(&self, i: usize) -> CubicSmoothSample {
        let pts = &self.points;
        let p = pts[i];
        if i == 0 || i + 1 == pts.len() {
            return p;
        }
        let first = pts.partition_point(|q| q.timestamp_ms <= p.timestamp_ms - WINDOW_MS);
        let end = pts.partition_point(|q| q.timestamp_ms < p.timestamp_ms + WINDOW_MS);
        let (mut sw, mut st, mut stt) = (0.0, 0.0, 0.0);
        let (mut offset, mut slope) = (Point2::ZERO, Point2::ZERO);
        for j in first..end {
            let q = pts[j];
            let t = (q.timestamp_ms - p.timestamp_ms) / WINDOW_MS;
            let interval = (pts[(j + 1).min(pts.len() - 1)].timestamp_ms
                - pts[j.saturating_sub(1)].timestamp_ms)
                * 0.5;
            let w = interval.clamp(0.05, WINDOW_MS) * (1.0 - t * t).powi(2);
            let delta = q.pos.sub(p.pos);
            sw += w;
            st += w * t;
            stt += w * t * t;
            offset = offset.add(delta.scale(w));
            slope = slope.add(delta.scale(w * t));
        }
        let det = sw * stt - st * st;
        if det < 1e-8 {
            return p;
        }
        let correction = offset.scale(stt).sub(slope.scale(st)).scale(1.0 / det);
        let before = p.pos.sub(pts[first].pos);
        let after = pts[end - 1].pos.sub(p.pos);
        let gain = if before.length().min(after.length()) * self.zoom > 4.0 {
            let alignment =
                (before.x * after.x + before.y * after.y) / (before.length() * after.length());
            ((alignment + 0.85) / 0.85).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let gain = gain.min(12.0 / (self.zoom * correction.length()).max(0.001));
        CubicSmoothSample {
            pos: p.pos.add(correction.scale(gain)),
            ..p
        }
    }

    fn stable_end(&self) -> usize {
        let mut end = self.fixed;
        let latest = self.points.last().unwrap().timestamp_ms;
        while end + 3 < self.points.len() && self.points[end + 2].timestamp_ms + WINDOW_MS < latest
        {
            end += 1;
        }
        end
    }

    fn advance(&mut self, end: usize) {
        self.fixed = end;
        if end < 2 {
            return;
        }
        // The first tangent needs knot end-1, and its first time weight needs
        // one sample outside the left edge of that knot's fitting window.
        let earliest = self.points[end - 1].timestamp_ms - WINDOW_MS;
        let remove = self
            .points
            .partition_point(|p| p.timestamp_ms <= earliest)
            .saturating_sub(1);
        self.points.drain(..remove);
        self.fixed -= remove;
    }

    fn prediction(&self, age_ms: f64) -> Option<CubicSmoothSample> {
        if self.points.len() < 2 || age_ms >= PREDICTION_LIFETIME_MS {
            return None;
        }
        let end = *self.points.last()?;
        let from = self.points[..self.points.len() - 1]
            .iter()
            .rev()
            .find(|p| end.timestamp_ms - p.timestamp_ms >= 10.0)
            .unwrap_or(&self.points[0]);
        let ms = end.timestamp_ms - from.timestamp_ms;
        let delta = end.pos.sub(from.pos);
        let length = delta.length() * self.zoom;
        if !(1.0..=40.0).contains(&ms) || length < 0.3 || end.pressure <= 0.0 {
            return None;
        }
        let fraction = (10.0 / ms).min(20.0 / length) * (1.0 - age_ms / PREDICTION_LIFETIME_MS);
        Some(CubicSmoothSample {
            pos: end.pos.add(delta.scale(fraction)),
            ..end
        })
    }

    fn tangent(&self, a: Point2, b: Point2, c: Point2) -> Point2 {
        let u = b.sub(a);
        let v = c.sub(b);
        let unit = |p: Point2| {
            if p.length() > 0.0 {
                p.scale(1.0 / p.length())
            } else {
                Point2::ZERO
            }
        };
        if u.length() * self.zoom < 0.001 {
            return unit(v);
        }
        if v.length() * self.zoom < 0.001 {
            return unit(u);
        }
        unit(u).add(unit(v)).scale(0.5)
    }

    fn draw(
        &self,
        core: &mut CoreState,
        session: &mut ActiveStrokeSession,
        range: Range<usize>,
        params: BrushDrawParams,
    ) {
        debug_assert!(!range.is_empty());
        let last = self.points.len() - 1;
        let mut a = self.fit(range.start.saturating_sub(1));
        let mut b = self.fit(range.start);
        let mut c = self.fit(range.start + 1);
        let hollow = session.begin_hollow_batch(params);
        for i in range {
            let d = self.fit((i + 2).min(last));
            let arm = b.pos.distance(c.pos) / 3.0;
            let c1 = b.pos.add(self.tangent(a.pos, b.pos, c.pos).scale(arm));
            let c2 = c.pos.sub(self.tangent(b.pos, c.pos, d.pos).scale(arm));
            core.draw_cubic_controls(session, b, c, c1, c2, None, params);
            (a, b, c) = (b, c, d);
        }
        core.finish_hollow_batch(session, params, hollow);
    }
}

impl CoreState {
    pub(super) fn feed_streamline(
        &mut self,
        session: &mut ActiveStrokeSession,
        sample: CubicSmoothSample,
        params: BrushDrawParams,
    ) {
        if !sample.pos.is_finite() {
            return;
        }
        let mut line = session.streamline.take().unwrap();
        if line.points.is_empty() {
            line.points
                .push(self.stroke_smoother.smooth_previous.unwrap());
        }
        self.stroke_smoother.smooth_older = line.points.last().copied();
        self.stroke_smoother.smooth_previous = Some(sample);
        line.points.push(sample);
        line.arrival = MonotonicInstant::now();
        let may_touch =
            !self.active_doc().in_brush_preview() && line.may_touch_canvas(self, session, params);
        let end = line.stable_end();
        if end > line.fixed {
            line.draw(self, session, line.fixed..end, params);
            if self.active_doc().in_brush_preview() {
                // A provisional batch is discarded at the end of this frame.
                // Avoid sliding its whole sample array for every contact.
                line.fixed = end;
            } else {
                line.advance(end);
            }
        }
        session.last_point = sample.pos;
        session.last_radius = sample.radius;
        session.has_curve_control = true;
        session.streamline = Some(line);
        if may_touch {
            crate::native_bridge::bump_pixel_revision();
        }
    }

    pub(super) fn finish_streamline(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) {
        let line = session.streamline.take().unwrap();
        let may_touch = line.may_touch_canvas(self, session, params);
        if let Some(p) = line.points.last() {
            line.draw(self, session, line.fixed..line.points.len() - 1, params);
            session.last_point = p.pos;
            session.last_radius = p.radius;
        }
        if may_touch {
            crate::native_bridge::bump_pixel_revision();
        }
    }

    /// Present the revisable tail using the real brush and layer composition. The
    /// temporary pixel and brush state exists only for the duration of this pull.
    pub(crate) fn with_canvas_preview<R>(
        &mut self,
        present: impl FnOnce(&mut LiveDocument) -> R,
    ) -> R {
        let result = self.draw_canvas_preview(present);
        self.active_doc().start_shared_copy();
        result
    }

    fn draw_canvas_preview<R>(&mut self, present: impl FnOnce(&mut LiveDocument) -> R) -> R {
        self.flush_pending_scene3d_interactive_render();
        let Some(stroke) = self.active_doc().active_stroke.as_ref() else {
            return present(self.active_doc_mut());
        };
        // These tools have their own live marks and must never stamp the pen
        // preset (including when virtual pressure is active).
        if stroke.grab_device.is_some()
            || stroke.intersect_eraser_active
            || stroke.uses_direct_input()
        {
            if (stroke.grab_device.is_some() && stroke.drag_origin == stroke.last_point)
                || (stroke.intersect_eraser_active && stroke.intersect_eraser_points.is_empty())
                || (stroke.uses_direct_input()
                    && !stroke.pending_start_stamp
                    && stroke.stroke_residual <= 0.001)
            {
                return present(self.active_doc_mut());
            }
            let mut session = self.active_doc_mut().active_stroke.take().unwrap();
            if !self
                .active_doc_mut()
                .begin_brush_preview(&session.layer_id, false)
            {
                self.active_doc_mut().active_stroke = Some(session);
                return present(self.active_doc_mut());
            }
            if session.grab_device.is_some() {
                self.apply_grab_sym(&session, session.last_point);
            } else if session.uses_direct_input() {
                self.draw_direct_tip(&mut session);
            } else {
                self.active_doc_mut().paint_intersect_eraser_preview(
                    &session.layer_id,
                    &session.intersect_eraser_points,
                );
            }
            let frame = present(self.active_doc_mut());
            self.active_doc_mut().end_brush_preview();
            self.active_doc_mut().active_stroke = Some(session);
            return frame;
        }
        let contacts = match &stroke.pressure_source {
            super::PressureSource::Virtual(pen) => pen.preview(),
            _ => Vec::new(),
        };
        let pending_cubic = stroke.streamline.is_none() && self.stroke_smoother.smooth_have_tangent;
        if !pending_cubic
            && !stroke.pending_start_stamp
            && contacts.is_empty()
            && !stroke
                .streamline
                .as_ref()
                .is_some_and(|l| l.points.len() >= 2)
        {
            return present(self.active_doc_mut());
        }
        let params = self.stroke_draw_params(self.active_doc().painting_selection());
        let mut session = self.active_doc_mut().active_stroke.take().unwrap();
        if !self
            .active_doc_mut()
            .begin_brush_preview(&session.layer_id, params.is_hollow_active(session.is_erase))
        {
            self.active_doc_mut().active_stroke = Some(session);
            return present(self.active_doc_mut());
        }
        let hollow = session.begin_hollow_batch(params);
        let checkpoint = (
            session.seed,
            session.dab_index,
            session.stroke_distance_px,
            session.stroke_residual,
            session.last_point,
            session.last_radius,
            session.hollow_stamp_points.len(),
            session.smudge_state.clone(),
        );
        // A tablet can report movement before usable pressure. Keep a
        // contact visible at the sample until the first stroke dab exists.
        let awaiting_pressure = matches!(session.pressure_source, super::PressureSource::Stylus(_))
            && session.dab_index == 0
            && session.start_raw_pressure < 0.05
            && session.last_mapped_pressure < 0.05;
        if contacts.is_empty() && session.pending_start_stamp {
            self.stamp_initial_contact(&mut session, None, params);
        } else if contacts.is_empty() && pending_cubic {
            let smoother = self.stroke_smoother.clone();
            self.finish_cubic_smoothing(&mut session, params);
            self.finish_preview_tip(&mut session, params, awaiting_pressure);
            self.stroke_smoother = smoother;
        } else if contacts.is_empty() {
            let line = session.streamline.take().unwrap();
            let last = line.points.len() - 1;
            let age = line.arrival.elapsed().as_secs_f64() * 1000.0;
            line.draw(self, &mut session, line.fixed..last, params);
            if !awaiting_pressure && let Some(tip) = line.prediction(age) {
                let end = line.points[last];
                let delta = tip.pos.sub(end.pos).scale(1.0 / 3.0);
                self.draw_cubic_controls(
                    &mut session,
                    end,
                    tip,
                    end.pos.add(delta),
                    tip.pos.sub(delta),
                    None,
                    params,
                );
                session.last_point = tip.pos;
                crate::native_bridge::request_prediction_frame();
            }
            self.finish_preview_tip(&mut session, params, awaiting_pressure);
            session.streamline = Some(line);
        } else {
            session = self.preview_pressure_contacts(session, contacts, params);
        }
        self.finish_hollow_batch(&mut session, params, hollow);
        let frame = present(self.active_doc_mut());
        self.active_doc_mut().end_brush_preview();
        let (seed, index, distance, residual, point, radius, hollow_len, smudge) = checkpoint;
        session.seed = seed;
        session.dab_index = index;
        session.stroke_distance_px = distance;
        session.stroke_residual = residual;
        session.last_point = point;
        session.last_radius = radius;
        session.hollow_stamp_points.truncate(hollow_len);
        session.smudge_state = smudge;
        self.active_doc_mut().active_stroke = Some(session);
        frame
    }

    // Use the same minimum coverage for a preview and a confirmed tap.
    // Until release, don't assume a pressureless contact is a full tap.
    pub(super) fn stamp_initial_contact(
        &mut self,
        session: &mut ActiveStrokeSession,
        tap_radius: Option<f32>,
        params: BrushDrawParams,
    ) {
        // A contact can sit at the corner of four texels. Reach at least the
        // closest center even with a hard brush (sqrt(0.5² + 0.5²) texels).
        let radius = match tap_radius {
            Some(r) => r,
            None if session.start_raw_pressure > 0.001 => session.last_radius,
            None => 0.0,
        };
        // The pen preset also drives flow from pressure. Only adjust this dab,
        // leaving the recorded pressure and subsequent motion unchanged.
        let actual = session.last_mapped_pressure;
        session.last_mapped_pressure = actual.max(0.05);
        self.commit_start_stamp_for_session(session, radius.max(0.75), params);
        session.last_mapped_pressure = actual;
    }

    fn finish_preview_tip(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
        awaiting_pressure: bool,
    ) {
        let continuous = session.pressure_source.enabled()
            && !params.snap_to_pixel
            && !params.is_hollow_active(session.is_erase);
        let tip_r = preview_tip_radius(params);
        let widened = continuous && session.last_radius < tip_r;
        if continuous {
            session.last_radius = session.last_radius.max(tip_r);
        }
        let actual = session.last_mapped_pressure;
        if continuous && awaiting_pressure {
            session.last_radius = session.last_radius.max(0.75);
            session.last_mapped_pressure = actual.max(0.05);
        }
        let force = continuous && (session.dab_index == 0 || awaiting_pressure || widened);
        self.flush_stroke_end_stamp(session, params, force);
        session.last_mapped_pressure = actual;
    }

    // Preview pending raw input through the same stabilizer, pressure curve,
    // spacing and brush as committed ink. Save only motion/filter state. The
    // outer preview owns the tile transaction and the dab/paint checkpoint.
    fn preview_pressure_contacts(
        &mut self,
        mut session: ActiveStrokeSession,
        contacts: Vec<misa_rin_creative::virtual_pressure::Contact>,
        params: BrushDrawParams,
    ) -> ActiveStrokeSession {
        let smoother = self.stroke_smoother.clone();
        let perspective = self.active_doc().perspective.clone();
        let filters = (
            session.stabilizer.clone(),
            session.speed_smoother.clone(),
            session.streamline.clone(),
        );
        let motion = (
            session.last_timestamp_ms,
            session.prev_control_point,
            session.prev_control_radius,
            session.has_curve_control,
            session.pending_start_stamp,
            session.start_raw_pressure,
            session.smoothed_stylus_pressure,
            session.last_mapped_pressure,
            session.last_drawing_speed,
            session.last_drawing_angle,
            session.last_tilt_x,
            session.last_tilt_y,
            session.last_barrel_rotation_deg,
        );
        let tool = if self.active_doc().painting_selection() {
            super::CanvasTool::SelectionPen
        } else if session.is_erase {
            super::CanvasTool::Eraser
        } else {
            super::CanvasTool::Pen
        };
        self.active_doc_mut().active_stroke = Some(session);
        for mut contact in contacts {
            // The virtual estimator forecasts a possible lift down to zero.
            // Until lift is confirmed keep a fine, connected live tip. Only
            // the preview sees this minimum, never recorded pressure or ink.
            contact.pressure = contact.pressure.max(0.12);
            self.apply_virtual_contact(tool.clone(), contact, params);
        }
        session = self.active_doc_mut().active_stroke.take().unwrap();
        if let Some(line) = session.streamline.take() {
            if line.points.len() >= 2 {
                line.draw(
                    self,
                    &mut session,
                    line.fixed..line.points.len() - 1,
                    params,
                );
            }
        } else if self.stroke_smoother.cubic_enabled {
            self.finish_cubic_smoothing(&mut session, params);
        }
        if session.pending_start_stamp {
            self.stamp_initial_contact(&mut session, None, params);
        } else {
            self.finish_preview_tip(&mut session, params, false);
        }
        self.active_doc_mut().perspective = perspective;
        self.stroke_smoother = smoother;
        (
            session.stabilizer,
            session.speed_smoother,
            session.streamline,
        ) = filters;
        (
            session.last_timestamp_ms,
            session.prev_control_point,
            session.prev_control_radius,
            session.has_curve_control,
            session.pending_start_stamp,
            session.start_raw_pressure,
            session.smoothed_stylus_pressure,
            session.last_mapped_pressure,
            session.last_drawing_speed,
            session.last_drawing_angle,
            session.last_tilt_x,
            session.last_tilt_y,
            session.last_barrel_rotation_deg,
        ) = motion;
        session
    }
}

#[cfg(test)]
mod tests;
