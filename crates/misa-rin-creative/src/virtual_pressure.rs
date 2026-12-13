//! A pressure source for position-only pointers. All time is in event milliseconds,
//! distance in logical screen pixels. No brush, radius or rendered pixels enter here.
use crate::Point2;
use std::collections::VecDeque;

// A button reports release only after the last drag. Keep just the contacts
// which could still belong to the unloading phase, in logical screen pixels.
const RELEASE_WINDOW: f64 = 156.0;
const MAX_CONTACTS: usize = 192;

#[derive(Clone, Copy, Debug)]
struct Reading {
    contact: Contact,
    distance: f64,
}

#[derive(Clone, Debug)]
pub struct VirtualPressure {
    zoom: f64,
    last: Point2,
    time: f64,
    cadence: f64,
    travelled: f64,
    velocity: f64,
    cruise: f64,
    direction: Point2,
    pressure: f64,
    rest: Option<(f64, f64)>,
    start_time: f64,
    anchor: Point2,
    initial_load: f64,
    committed_distance: f64,
    pending: VecDeque<Reading>,
}

/// A sparse input interval can contain contact that the OS didn't report, e.g.
/// holding the button down before the first motion, or a down/up-only flick.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub position: Point2,
    pub timestamp_ms: f64,
    pub pressure: f64,
}

impl VirtualPressure {
    pub fn new(position: Point2, timestamp_ms: f64, zoom: f64) -> Self {
        let timestamp_ms = if timestamp_ms.is_finite() {
            timestamp_ms
        } else {
            0.0
        };
        Self {
            zoom: if zoom.is_finite() {
                zoom.clamp(0.05, 64.0)
            } else {
                1.0
            },
            last: position,
            time: timestamp_ms,
            cadence: 8.0,
            travelled: 0.0,
            velocity: 0.0,
            cruise: 0.0,
            direction: Point2::ZERO,
            pressure: 0.0,
            rest: None,
            start_time: timestamp_ms,
            anchor: position,
            initial_load: 0.0,
            committed_distance: 0.0,
            pending: VecDeque::new(),
        }
    }

    /// Emit final raw moves and (on lift) the pressure for pointer-up. The
    /// renderer can present the provisional window immediately via preview().
    pub fn sample(&mut self, pos: Point2, time: f64, lift: bool) -> (Vec<Contact>, f64) {
        let mut moves = Vec::new();
        if !time.is_finite() || !pos.distance(self.last).is_finite() {
            if lift {
                return (self.take_contacts(), 0.0);
            }
            return (moves, self.pressure);
        }

        let previous = self.last;
        let before = self.travelled;
        let last_time = self.time;
        let (extra, load) = self.estimate(pos, time, lift);
        if self.travelled < 0.05 {
            // A stationary tap reports its peak at lift. Do not turn the
            // first few milliseconds of hesitation into a full start dab.
            return (moves, load);
        }

        if before < 0.05 {
            let dwell = (last_time - self.start_time).max(0.0);
            let hold = extra.filter(|c| c.position == previous);
            let duration = hold.map_or(dwell, |c| c.timestamp_ms - self.start_time);
            self.initial_load = deliberate_hold(duration);
            if self.initial_load > 0.0 {
                self.pending.push_back(Reading {
                    distance: 0.0,
                    contact: Contact {
                        position: previous,
                        timestamp_ms: self.start_time + duration,
                        pressure: self.initial_load,
                    },
                });
            }
        }
        if let Some(contact) = extra.filter(|c| c.position != previous) {
            self.pending.push_back(Reading {
                distance: before + previous.distance(contact.position) * self.zoom,
                contact,
            });
        }
        if !lift {
            let reading = Reading {
                distance: self.travelled,
                contact: Contact {
                    position: pos,
                    timestamp_ms: time,
                    pressure: load,
                },
            };
            if let Some(last) = self.pending.back_mut()
                && self.travelled - last.distance < 0.05
            {
                last.contact.pressure = load;
            } else {
                self.pending.push_back(reading);
            }
            while self.pending.len() > MAX_CONTACTS
                || self
                    .pending
                    .front()
                    .is_some_and(|r| self.travelled - r.distance > RELEASE_WINDOW)
            {
                let reading = self.pending.pop_front().unwrap();
                self.committed_distance = reading.distance;
                moves.push(self.resolve(reading, None));
            }
            return (moves, load);
        }

        // A normal release includes the last part of the drag, even if the
        // operating system repeats its coordinates on up. An intentional
        // pause can leave a loaded nib at that same position.
        let held = self.end_hold();
        let contacts = self.release(held, true);
        self.pending.clear();
        (contacts, load * held)
    }

    /// Drain without inferring a lift when a real tablet takes over mid-stroke.
    pub fn take_contacts(&mut self) -> Vec<Contact> {
        let moves = self
            .pending
            .iter()
            .map(|&r| self.resolve(r, None))
            .collect();
        self.pending.clear();
        moves
    }

    fn end_hold(&self) -> f64 {
        self.rest
            .map_or(0.0, |(since, _)| deliberate_hold(self.time - since))
    }

    pub fn preview(&self) -> Vec<Contact> {
        self.release(self.end_hold(), false)
    }

    fn release(&self, held: f64, lift: bool) -> Vec<Contact> {
        let mut contacts = Vec::with_capacity(self.pending.len() + 1);
        for &reading in &self.pending {
            if self.travelled - reading.distance < 0.05 && held == 0.0 {
                // A single drag followed by a duplicate up still needs an
                // interior pressure sample between the two zero endpoints.
                if contacts.is_empty() && self.committed_distance == 0.0 {
                    contacts.push(Contact {
                        position: self.anchor.lerp(reading.contact.position, 0.5),
                        timestamp_ms: (self.start_time + reading.contact.timestamp_ms) * 0.5,
                        pressure: reading.contact.pressure.max(response(self.cadence, 28.0)),
                    });
                }
                // Leave the endpoint to pointer-up. Passing it as a move first
                // would low-pass its zero pressure and commit a round cap.
                if lift {
                    continue;
                }
            }
            contacts.push(self.resolve(reading, Some(held)));
        }
        contacts
    }

    fn resolve(&self, reading: Reading, release: Option<f64>) -> Contact {
        let mut contact = reading.contact;
        if reading.distance <= 0.0 {
            return contact;
        }
        // The time response estimates sustained force. Limit how much of
        // that force can already be present during initial contact or remain
        // during lift. Short strokes must still have room for peak pressure.
        let half = self.travelled * 0.45;
        let entry = ramp(reading.distance / half.min(76.0));
        contact.pressure *= self.initial_load + (1.0 - self.initial_load) * entry;
        if let Some(held) = release {
            // Very dense input may hit the count limit before the distance
            // limit. Join the last committed contact at its original load.
            let span = (50.0 + 56.0 * self.cruise)
                .min(RELEASE_WINDOW)
                .min(half)
                .min(self.travelled - self.committed_distance);
            let remaining = self.travelled - reading.distance;
            let exit = ramp(remaining / span);
            contact.pressure *= held + (1.0 - held) * exit;
        }
        contact
    }

    /// Estimate the sustained load, before resolving contact and lift.
    /// A lift never extends the pointer path. A pause is observable even when
    /// the OS sends no stationary moves at all.
    fn estimate(&mut self, pos: Point2, time: f64, lift: bool) -> (Option<Contact>, f64) {
        let elapsed = time - self.time;
        let distance = pos.distance(self.last) * self.zoom;
        if !distance.is_finite() || !time.is_finite() {
            return (None, self.pressure);
        }
        if self.travelled >= 0.05 && distance < 0.05 {
            // A mouse-up often repeats the last move. Count the time beyond a
            // normal reporting interval, whether or not stationary moves arrive.
            let (start, load) = *self.rest.get_or_insert((self.time, self.pressure));
            let pause = (time - start - 16.0).max(0.0);
            self.advance(pos, time);
            self.pressure = load + (1.0 - load) * response(pause, 64.0);
            return (
                None,
                if lift && pause == 0.0 {
                    0.0
                } else {
                    self.pressure
                },
            );
        }
        self.rest = None;
        let mut contact = None;
        if self.travelled < 0.05 && distance >= 0.05 {
            // Reserve a normal input interval for the movement at the end of a hold.
            let hold = elapsed - (self.cadence * 2.0).max(distance / 0.5);
            if hold > 18.0 && !lift {
                let stamp = self.time + hold;
                let pressure = self.advance(self.last, stamp);
                contact = Some(Contact {
                    position: self.last,
                    timestamp_ms: stamp,
                    pressure,
                });
            } else if lift {
                // Two endpoint samples at zero pressure alone cannot describe a stroke.
                let middle = self.last.lerp(pos, 0.5);
                let stamp = self.time + elapsed.max(0.0) * 0.5;
                // At least one interval of contact is missing. Estimate its
                // peak before unloading, even on a sub-frame down/up pair.
                let pressure = self
                    .advance(middle, stamp)
                    .max(response(self.cadence, 28.0));
                self.pressure = pressure;
                contact = Some(Contact {
                    position: middle,
                    timestamp_ms: stamp,
                    pressure,
                });
            }
        }
        let load = self.advance(pos, time);
        let pressure = if lift && self.travelled >= 0.05 {
            0.0
        } else if lift {
            // A zero-duration click still made contact. Distinguish it from
            // a tablet that never reported any pressure at all.
            load.max(0.01)
        } else {
            load
        };
        (contact, pressure)
    }

    fn advance(&mut self, pos: Point2, time: f64) -> f64 {
        let delta = pos.sub(self.last).scale(self.zoom);
        let distance = delta.length();
        let elapsed = time - self.time;
        // Coalesced samples still have a distance, but duplicate timestamps
        // must never fabricate dwell or corrupt the input cadence.
        let dt = if elapsed > 0.05 {
            if elapsed < 32.0 {
                self.cadence += 0.2 * (elapsed - self.cadence);
            }
            self.time = time;
            elapsed.min(300.0)
        } else if distance > 0.0 {
            self.cadence
        } else {
            return self.pressure;
        };
        self.last = pos;
        let speed = distance / dt;
        let previous = self.velocity;
        let first = self.travelled < 0.05;
        self.velocity = if first {
            speed
        } else {
            previous + (speed - previous) * response(dt, 14.0)
        };
        let mut turn = 0.0;
        if distance > 0.01 {
            let direction = delta.scale(1.0 / distance);
            if !first {
                turn = (1.0 - direction.dot(self.direction)).clamp(0.0, 1.0);
            }
            self.direction = direction;
        }
        self.travelled += distance;
        // Longer residence at a point loads the nib. During motion the same
        // contact relaxes towards a lower load, quickly when accelerating.
        // Compare two time scales to distinguish a deliberate flick from a
        // steady fast stroke. A single noisy event shouldn't unload the nib.
        self.cruise = if first {
            speed
        } else {
            self.cruise + (speed - self.cruise) * response(dt, 68.0)
        };
        let speed_load = 1.0 / (1.0 + (self.velocity / 2.25).powf(1.3));
        let flick = ((self.velocity - self.cruise) / 0.9).clamp(0.0, 1.0)
            * ((self.velocity - 0.85) / 2.35).clamp(0.0, 1.0);
        let target = (speed_load + 0.08 * turn).min(1.0) * (1.0 - 0.78 * flick);
        let loading = target > self.pressure;
        let tau = if loading { 28.0 } else { 21.0 - 9.0 * flick };
        self.pressure += (target - self.pressure) * response(dt, tau);
        self.pressure.clamp(0.0, 1.0)
    }
}

fn deliberate_hold(ms: f64) -> f64 {
    let t = ((ms - 52.0) / 64.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ramp(t: f64) -> f64 {
    (std::f64::consts::FRAC_PI_2 * t.clamp(0.0, 1.0))
        .sin()
        .powf(0.72)
}

fn response(dt: f64, tau: f64) -> f64 {
    1.0 - (-dt / tau).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pen() -> VirtualPressure {
        VirtualPressure::new(Point2::ZERO, 0.0, 1.0)
    }

    fn x(px: f64) -> Point2 {
        Point2::new(px, 0.0)
    }

    #[test]
    fn tap_weight_follows_elapsed_time_not_event_count() {
        let mut prev = 0.0;
        for ms in [0.0, 6.0, 24.0, 60.0, 160.0] {
            let p = pen().estimate(Point2::ZERO, ms, true).1;
            assert!(p > prev && p <= 1.0);
            let mut dense = pen();
            for i in 1..10 {
                dense.estimate(Point2::ZERO, ms * i as f64 / 10.0, false);
            }
            assert!((dense.estimate(Point2::ZERO, ms, true).1 - p).abs() < 1e-9);
            prev = p;
        }
        assert!(prev > 0.95);
    }

    #[test]
    fn sparse_contact_stays_inside_the_input_interval() {
        let (hold, _) = pen().estimate(x(3.0), 140.0, false);
        let hold = hold.unwrap();
        assert_eq!(hold.position, Point2::ZERO);
        assert!((0.0..140.0).contains(&hold.timestamp_ms) && hold.pressure > 0.9);

        let (middle, up) = pen().estimate(x(65.0), 8.0, true);
        let middle = middle.unwrap();
        assert!((0.0..65.0).contains(&middle.position.x));
        assert!((0.0..8.0).contains(&middle.timestamp_ms));
        assert!(middle.pressure > 0.15 && up < middle.pressure);
    }

    #[test]
    fn equal_screen_motion_is_independent_of_zoom_and_report_rate() {
        for frames in [1, 3, 10] {
            let simulate = |hz: u32, zoom: f64| {
                let mut pen = VirtualPressure::new(Point2::ZERO, 0.0, zoom);
                let mut p = 0.0;
                for i in 1..=frames * hz / 60 {
                    let ms = 1000.0 * i as f64 / hz as f64;
                    p = pen.estimate(x(1.2 * ms / zoom), ms, false).1;
                }
                p
            };
            let expected = simulate(60, 1.0);
            for hz in [60, 120, 240] {
                for zoom in [0.25, 1.0, 4.0] {
                    assert!((simulate(hz, zoom) - expected).abs() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn duplicate_or_reversed_timestamps_do_not_add_dwell() {
        let mut pen = VirtualPressure::new(Point2::ZERO, 0.0, f64::NAN);
        let p = pen.estimate(x(5.0), 8.0, false).1;
        assert!(p > 0.0);
        for ms in [8.0, 7.0, f64::NAN, f64::INFINITY] {
            assert_eq!(pen.estimate(x(5.0), ms, false).1, p);
        }
        for i in 1..=32 {
            let v = pen.estimate(x(5.0 + i as f64), 8.0, false).1;
            assert!((0.0..=1.0).contains(&v));
        }
        assert!(pen.estimate(x(38.0), 16.0, false).1 > 0.0);
    }

    #[test]
    fn acceleration_unloads_and_slowing_down_recovers_pressure() {
        let mut pen = pen();
        let (mut pos, mut time) = (0.0, 0.0);
        let mut advance = |dx: f64, n: usize| {
            let mut p = 0.0;
            for _ in 0..n {
                time += 8.0;
                pos += dx;
                p = pen.estimate(x(pos), time, false).1;
            }
            p
        };
        let slow = advance(2.0, 18);
        let flick = advance(36.0, 6);
        let recovery = advance(2.0, 18);
        assert!(slow > 0.9 && flick < 0.2 && recovery > 0.9);
    }

    #[test]
    fn hold_at_end_is_measured_even_without_stationary_moves() {
        let mut moving = pen();
        for i in 1..=15 {
            moving.estimate(x(24.0 * i as f64), 8.0 * i as f64, false);
        }
        let end = x(360.0);
        let quick = moving.clone().estimate(end, 124.0, true).1;
        let held = moving.clone().estimate(end, 260.0, true).1;
        assert!(held > quick + 0.6);
        for ts in (128..260).step_by(8) {
            moving.estimate(end, ts as f64, false);
        }
        assert_eq!(held, moving.estimate(end, 260.0, true).1);
    }
}
