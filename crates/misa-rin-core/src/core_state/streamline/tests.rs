use super::*;
use crate::MisaRinEngine;
use crate::core_state::{DEVICE_STYLUS, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP};
use misa_rin_protocol::misarin::Commands;
use std::time::Duration;

fn sample(x: f64, y: f64, t: f64) -> CubicSmoothSample {
    CubicSmoothSample {
        pos: Point2::new(x, y),
        timestamp_ms: t,
        radius: 2.0,
        pressure: 0.72,
        speed: 0.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
        barrel_rotation_deg: 0.0,
    }
}

#[test]
fn fit_matches_reference_and_keeps_its_window_bounded() {
    let mut full = LiveStreamline::new(1.0);
    let mut live = LiveStreamline::new(1.0);
    for i in 0..2000 {
        let t = i as f64;
        let p = sample(
            30.0 + 3.0 * t,
            60.0 + 4.0 * (t * std::f64::consts::PI / 5.0).sin(),
            5.0 * t,
        );
        full.points.push(p);
        live.points.push(p);
        let end = live.stable_end();
        let offset = full.points.len() - live.points.len();
        for j in live.fixed..end {
            assert_eq!(live.fit(j).pos, full.fit(j + offset).pos);
            assert_eq!(live.fit(j + 1).pos, full.fit(j + 1 + offset).pos);
        }
        live.advance(end);
        assert!(live.points.len() < 32);
    }
    // Coordinates obtained from the accepted HTML prototype.
    assert!((full.fit(13).pos.y - 60.075342488230675).abs() < 1e-10);
    assert!((full.fit(47).pos.y - 59.924657511769325).abs() < 1e-10);
    assert_eq!(full.fit(0).pos, full.points[0].pos);
    assert_eq!(full.fit(1999).pos, full.points[1999].pos);
    let mut reversal = LiveStreamline::new(1.0);
    reversal.points = (0..21)
        .map(|i| sample(50.0 - (i as f64 - 10.0).abs() * 3.0, 40.0, i as f64 * 5.0))
        .collect();
    assert_eq!(reversal.fit(10).pos, reversal.points[10].pos);
    assert_eq!(
        reversal.tangent(
            reversal.fit(9).pos,
            reversal.fit(10).pos,
            reversal.fit(11).pos
        ),
        Point2::ZERO
    );
    reversal.zoom = 2.0;
    reversal.points = vec![sample(0.0, 0.0, 0.0), sample(60.0, 0.0, 10.0)];
    assert_eq!(reversal.prediction(0.0).unwrap().pos.x, 70.0);
    assert_eq!(reversal.prediction(16.0).unwrap().pos.x, 65.0);
    assert!(reversal.prediction(32.0).is_none());
}

#[test]
fn dense_chords_keep_fractional_spacing_and_dabs_on_exact_boundaries() {
    let dir = std::env::temp_dir().join(format!("misarin-dab-step-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("spacing".into(), 48, 48, 0)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    let shared = engine.shared_core();
    {
        let mut core = shared.lock().unwrap();
        let mut params = BrushDrawParams::from_preset(&core.effective_brush_preset());
        params.spacing = 0.02;
        params.use_auto_spacing = false;
        core.handle_pointer_event(POINTER_DOWN, 2.0, 4.0, 0.7, 0.0, 0.0, DEVICE_STYLUS, 0, 1.0);
        let s = core.active_doc_mut().active_stroke.as_mut().unwrap();
        s.pressure_source = crate::document::PressureSource::Constant;
        s.brush_dynamics.spacing.enabled = false;
        for (ratio, isotropic) in [(1.0, true), (1.0, false), (0.4, false)] {
            params.ratio = ratio;
            params.isotropic_spacing = isotropic;
            s.scratch_dabs.clear();
            let mut residual = f32::NAN;
            let mut x = 2.0;
            for step in [0.125, 0.25, 0.125, 0.625, 0.25, 1.0, 0.125, 0.125] {
                super::super::sample_brush_dabs_along_chord(
                    s,
                    x,
                    4.0,
                    x + step,
                    4.0,
                    1.0,
                    1.0,
                    0.7,
                    0.7,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    params,
                    0xff00_0000,
                    &mut residual,
                );
                x += step;
                assert_eq!(residual, (x - 2.0) % 0.5);
                assert_eq!(s.scratch_dabs.len(), ((x - 2.0) / 0.5) as usize);
            }
            for (i, dab) in s.scratch_dabs.iter().enumerate() {
                assert_eq!((dab.x, dab.y), (2.5 + i as f32 * 0.5, 4.0));
            }
        }
        core.handle_pointer_event(
            POINTER_CANCEL,
            2.0,
            4.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2.0,
        );
    }
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn frame_pulls_are_reversible_for_wash_buildup_hollow_and_pixel_brushes() {
    let dir = std::env::temp_dir().join(format!("misarin-live-streamline-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("流线".into(), 192, 72, 0xffff_ffff)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine.set_streamline_enabled(true).unwrap();
    engine.set_pen_size(12.0).unwrap();
    engine.set_stabilizer_strength(0.0).unwrap();
    let core = engine.shared_core();
    let mut core = core.lock().unwrap();
    let original = core.active_doc().composite_argb();
    let pointer = |c: &mut CoreState, kind, x, t| {
        c.handle_pointer_event(
            kind,
            x,
            36.0,
            if kind == POINTER_UP { 0.0 } else { 0.72 },
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            t,
        );
    };
    let frame = |c: &mut CoreState| c.with_canvas_preview(|doc| doc.ensure_composite_rgba(false));
    for mode in ["wash", "buildup", "hollow", "pixel"] {
        let mut preset = core.effective_brush_preset();
        preset.paint_mode = if mode == "buildup" { 1 } else { 0 };
        preset.hollow_enabled = mode == "hollow";
        preset.snap_to_pixel = mode == "pixel";
        preset.opacity = 0.72;
        core.brush_library.save_preset(preset).unwrap();
        let mut expected = Vec::new();
        for pull in [false, true] {
            pointer(&mut core, POINTER_DOWN, 20.0, 100.0);
            for i in 1..=20 {
                pointer(
                    &mut core,
                    POINTER_MOVE,
                    20.0 + 6.0 * i as f64,
                    100.0 + 5.0 * i as f64,
                );
                if pull {
                    let layer = core
                        .active_doc()
                        .selected_layer()
                        .unwrap()
                        .pixels
                        .as_ref()
                        .clone();
                    let count = core
                        .active_doc()
                        .tile_undo_recorder
                        .as_ref()
                        .unwrap()
                        .tiles
                        .len();
                    let rev = core.active_doc().revision;
                    frame(&mut core);
                    assert_eq!(
                        &layer,
                        core.active_doc().selected_layer().unwrap().pixels.as_ref()
                    );
                    assert_eq!(
                        count,
                        core.active_doc()
                            .tile_undo_recorder
                            .as_ref()
                            .unwrap()
                            .tiles
                            .len()
                    );
                    assert_eq!(rev, core.active_doc().revision);
                }
            }
            // Sample the same final position with and without tip extrapolation.
            let at = |c: &mut CoreState, arrival| {
                c.active_doc_mut()
                    .active_stroke
                    .as_mut()
                    .unwrap()
                    .streamline
                    .as_mut()
                    .unwrap()
                    .arrival = arrival;
                frame(c)
            };
            let now = MonotonicInstant::now();
            let predicted = at(&mut core, now + Duration::from_secs(1));
            let settled = at(&mut core, now - Duration::from_millis(40));
            assert!(predicted != settled, "{mode}: tip must retract on idle");
            pointer(&mut core, POINTER_UP, 140.0, 210.0);
            let result = frame(&mut core);
            assert!(
                settled == result,
                "{mode}: lifting at zero pressure must leave the settled tip intact"
            );
            if pull {
                assert!(expected == result, "{mode}: presentation changed final ink");
            }
            expected = result;
            assert!(core.active_doc_mut().undo(10));
            assert!(core.active_doc().composite_argb() == original);
            assert!(core.active_doc_mut().redo(10));
            assert!(frame(&mut core) == expected);
            assert!(core.active_doc_mut().undo(10));
        }
        pointer(&mut core, POINTER_DOWN, 30.0, 400.0);
        pointer(&mut core, POINTER_MOVE, 100.0, 410.0);
        frame(&mut core);
        pointer(&mut core, POINTER_CANCEL, 100.0, 420.0);
        assert!(core.active_doc().composite_argb() == original);
    }
    drop(core);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn trimmed_stabilizer_matches_unbounded_history_for_every_sealed_span() {
    for (strength, streamline) in [
        (0.04, false),
        (0.20, false),
        (0.52, true),
        (1.0, false),
        (1.0, true),
    ] {
        let radius = StrokeStabilizer::radius_ms(strength);
        let mut live = LiveStreamline::with_radius(1.0, radius, streamline, false);
        let mut short = StrokeStabilizer::new();
        let mut full = StrokeStabilizer::new();
        let mut ms = 0.0;
        for i in 0..1000 {
            let dt = if i % 29 == 0 { 16.0 } else { 1.0 };
            ms += dt;
            let point = sample(ms * 0.44, 40.0 + 8.0 * (ms * 0.031).sin(), ms);
            short.push_point(point.pos, point.pressure, dt);
            full.push_point(point.pos, point.pressure, dt);
            live.points.push(point);
            let offset = i + 1 - live.points.len();
            let end = live.stable_end();
            if end > live.fixed {
                // Include both tangent neighbors. Discarding the oldest samples
                // must not change the curve at the sealed/live boundary.
                for j in live.fixed.saturating_sub(1)..=end + 1 {
                    let got = live.fitted(j, &short);
                    let reference = full.fitted_point(offset + j, live.radius_ms, 1.0, streamline);
                    assert!(got.pos.distance(reference) < 1e-9);
                    assert_eq!(got.pressure, point.pressure);
                }
                // Keep the same shared vertices as draw() when advancing.
                live.sealed = Some([end - 1, end, end + 1].map(|j| live.fitted(j, &short).pos));
            }
            assert_eq!(live.fitted(live.points.len() - 1, &short).pos, point.pos);
            if !streamline {
                assert!(live.prediction(0.0).is_none());
            }
            let drop = live.advance(end);
            short.discard_prefix(drop);
            assert!(live.points.len() <= (2.0 * live.radius_ms).ceil() as usize + 6);
        }
    }
}

#[test]
fn packet_clock_follows_real_intervals_and_recovers_after_a_pause() {
    let mut clock = PacketClock::default();
    for dt in [1.0, 4.25, 2.0, 15.5, 7.0, 29.0, 120.0] {
        assert_eq!(clock.step(dt), dt);
    }
    for raw in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!((1.0..=16.0).contains(&clock.step(raw)));
    }
    assert_eq!(clock.step(500.0), 140.0);
    // Four packets per 16 ms tick, then sixteen per tick and back.
    for period in [4, 1, 8, 4] {
        for _ in 0..3 {
            for _ in 1..16 / period {
                assert!(clock.step(0.0) >= 1.0);
            }
            clock.step(16.0);
        }
        assert_eq!(clock.step(0.0), f64::from(period));
        for _ in 2..16 / period {
            clock.step(0.0);
        }
        assert_eq!(clock.step(16.0), f64::from(period));
    }
    for _ in 0..3 {
        clock.step(4.0);
    }
    assert_eq!(clock.step(2.25), 2.25);
}

#[test]
fn grouped_timestamps_keep_the_same_stabilization_at_high_report_rates() {
    let dir = std::env::temp_dir().join(format!("misarin-tick-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let shared = engine.shared_core();
    let mut wave = |hz: usize, tick: f64, strength: f64, flow: f64| {
        engine.new_canvas(464, 96).unwrap();
        let mut core = shared.lock().unwrap();
        core.brush_library.select_preset("pen");
        core.active_tool = misa_rin_protocol::misarin::CanvasTool::Pen;
        core.active_doc_mut().view_zoom = 1.0;
        core.prefs.pen_stroke_width = 6.0;
        core.prefs.primary_color = 0xff00_0000;
        core.prefs.stylus_pressure_enabled = true;
        core.prefs.simulate_pen_pressure = false;
        core.prefs.stroke_stabilizer_strength = strength;
        core.prefs.streamline_strength = flow;
        // Same 10 Hz, 3 px tremor at 400 px/s. Quantize only the timestamp.
        for i in 0..=hz + 1 {
            let ms = i.min(hz) as f64 * 1000.0 / hz as f64;
            let raw = if tick > 0.0 {
                ((ms / tick).floor() * tick).floor()
            } else {
                ms
            };
            let phase = match i {
                0 => POINTER_DOWN,
                _ if i > hz => POINTER_UP,
                _ => POINTER_MOVE,
            };
            core.handle_pointer_event(
                phase,
                32.0 + 0.4 * ms,
                48.0 + 3.0 * (ms * std::f64::consts::TAU / 100.0).sin(),
                if i > hz { 0.0 } else { 0.75 },
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100_000.0 + raw,
            );
        }
        let pixels = &core.active_doc().selected_layer().unwrap().pixels;
        let mut sum = 0.0;
        for x in 132..332 {
            let (mut coverage, mut center) = (0.0, 0.0);
            for y in 0..96 {
                let alpha = (pixels[y * 464 + x] >> 24) as f64;
                coverage += alpha;
                center += alpha * (y as f64 + 0.5 - 48.0);
            }
            assert!(coverage > 0.0);
            sum += (center / coverage).powi(2);
        }
        (sum / 200.0).sqrt()
    };
    for hz in [125, 200, 1000] {
        for (strength, flow) in [(0.20, 0.0), (0.52, 0.0), (1.0, 1.0)] {
            let exact = wave(hz, 0.0, strength, flow);
            let coarse = wave(hz, 15.625, strength, flow);
            assert!(
                exact < 0.8 && (coarse - exact).abs() < 0.1,
                "{hz} Hz: {exact} vs {coarse}"
            );
        }
    }
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}
